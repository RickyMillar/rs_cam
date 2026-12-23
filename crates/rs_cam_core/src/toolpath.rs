//! Toolpath intermediate representation.
//!
//! Operations produce Toolpath (not G-code). G-code is a final serialization step.
//! This enables dressups, visualization, and analysis without G-code parsing.

use crate::geo::{P2, P3};
use crate::geometry::region_set::RegionSet;
use crate::surface::dropcutter::DropCutterGrid;

/// Clearance (mm) above the INPUT STOCK's material ceiling used by the
/// entry-descent post-pass ([`crate::dressup::optimize_entry_descents`]) to
/// split a long safe_z-to-cut-depth plunge into a rapid down to
/// `ceiling + PLUNGE_CLEARANCE_MM` followed by a shorter feed-plunge for the
/// remainder. Clears typical stock_to_leave plus scallop crest.
///
/// Historically (P1 W2) this clearance was measured from a per-XY
/// drop-cutter-sampled MESH height at emission time, inside each generator.
/// That mesh height understates remaining stock on `FromRemainingStock`
/// (rest-machining) ops — the mesh has no notion of "never actually cut
/// here yet" — so a rapid descending to mesh-height + clearance could (and
/// did: 151 rapid collisions on a Rivers rest pass) descend through real
/// material that a prior rough left behind. The ceiling is now always
/// measured against the actual input stock (dexel `max_top_z_in_disc`, or
/// the fresh-stock top when no dexel is available), evaluated once, after
/// generation, as a toolpath post-pass — never inside a generator.
pub const PLUNGE_CLEARANCE_MM: f64 = 2.0;

/// The clearance of a lifted link over ground that a tool has cut
/// (G-LIVELINK, [`crate::finish::surface_link::LinkCeiling::link_clearance`]).
///
/// Operator ruling 2026-11-27: 0.5 mm, "in case we lose a step somewhere".
/// One stock cell (0.2 mm on the job of that day) was the first value; the
/// operator asked for more room over a machine that can lose a step. The
/// clearance is never below one cell of the stock grid.
pub const MACHINED_GROUND_CLEARANCE_MM: f64 = 0.5;

/// Type of motion for a toolpath move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoveType {
    /// Rapid positioning (G0). Never used for cutting.
    Rapid,
    /// Linear feed move (G1) at specified feed rate (mm/min).
    Linear { feed_rate: f64 },
    /// Clockwise arc (G2) in the XY plane. I/J are offsets from start to center.
    ArcCW { i: f64, j: f64, feed_rate: f64 },
    /// Counter-clockwise arc (G3) in the XY plane. I/J are offsets from start to center.
    ArcCCW { i: f64, j: f64, feed_rate: f64 },
}

/// Per-move classification supplied by the toolpath generator.
///
/// Orthogonal to `MoveType` (kinematic class) and to `ToolpathSemanticTrace`
/// (range-level structural grouping). Lets the simulator distinguish a drill
/// peck from a v-carve plunge entry, and a retract from a feed-through-air,
/// without depending on a kinematic heuristic.
///
/// `Unknown` is a deprecation marker for generators that have not yet
/// migrated. All in-tree generators emit non-`Unknown` tags; the
/// simulator's kinematic classifier remains as the fallback for
/// `Unknown`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize, Hash,
)]
#[serde(rename_all = "snake_case")]
pub enum MoveIntent {
    /// Drill-cycle plunge (true end-cutting). Engagement metrics do not apply.
    Drilling,
    /// Milling op entering material with a near-pure plunge.
    EntryPlunge,
    /// K4 (feeds contract P3): a feed through air above an entry; it
    /// removes no material. The air lead of a dressup ramp or helix
    /// (`rapid_to_entry_top`), of a lap ladder and of the Pencil crease
    /// ramp. Every reader that names `EntryPlunge` names this intent in the
    /// same arm, except the span label (`compute::spans`).
    EntryApproach,
    /// Roughing material-removal feed.
    ClearingCut,
    /// Finishing-pass feed.
    FinishingCut,
    /// Helical entry into material.
    EntryHelix,
    /// Ramped entry into material.
    EntryRamp,
    /// Tool-position-to-tool-position transition at feed (not material removal).
    Linking,
    /// Lift off material before a rapid (no material removal).
    Retract,
    /// F-040: lead-in arc / tangent entry before the first cut move of a pass.
    /// Carries the dressup's `lead_in_feed_rate` (or the operation feed if
    /// unset). F-039's modulator skips these moves — the operator's lead-in
    /// feed is treated as user-tuned, not modulated.
    LeadIn,
    /// F-040: lead-out arc / tangent exit after the last cut move of a pass.
    LeadOut,
    /// K3: the rapid that the obstacle step puts at the start of a
    /// toolpath, to the obstacle plane above the first move
    /// (`compute::obstacle::clip_annotated_to_obstacles`). No other
    /// stage writes it. A reader that must skip this move reads this
    /// intent, not the move shape.
    ObstacleClearance,
    /// Fallback for legacy / unaware generators. Deprecation marker.
    #[default]
    Unknown,
}

impl MoveType {
    /// True for any cutting move (Linear, ArcCW, ArcCCW). False for Rapid.
    pub fn is_cutting(self) -> bool {
        !matches!(self, MoveType::Rapid)
    }

    /// Feed rate in mm/min, or None for rapids.
    pub fn feed_rate(self) -> Option<f64> {
        match self {
            MoveType::Linear { feed_rate } => Some(feed_rate),
            MoveType::ArcCW { feed_rate, .. } => Some(feed_rate),
            MoveType::ArcCCW { feed_rate, .. } => Some(feed_rate),
            MoveType::Rapid => None,
        }
    }

    /// Returns a copy of this `MoveType` with the feed rate rewritten to
    /// `feed_rate`, preserving the variant and any arc `i`/`j` offsets.
    /// `Rapid` carries no feed rate and is returned unchanged — callers
    /// don't need to special-case rapids before calling this.
    ///
    /// Canonical helper for feed-rewriting dressups (feed optimization,
    /// adaptive feed modulation) that must not disturb move geometry.
    pub fn with_feed_rate(self, feed_rate: f64) -> MoveType {
        match self {
            MoveType::Rapid => MoveType::Rapid,
            MoveType::Linear { .. } => MoveType::Linear { feed_rate },
            MoveType::ArcCW { i, j, .. } => MoveType::ArcCW { i, j, feed_rate },
            MoveType::ArcCCW { i, j, .. } => MoveType::ArcCCW { i, j, feed_rate },
        }
    }
}

/// A single toolpath move to a target position.
#[derive(Clone)]
pub struct Move {
    pub target: P3,
    pub move_type: MoveType,
    pub intent: MoveIntent,
    /// The highest feed (mm/min) this move may carry, or `None` for no
    /// limit. A planner writes it where a load rule lowers the feed of a
    /// move (C38 §15). Every later stage that rewrites the feed
    /// (`dressup::feed_modulation`, `dressup::feedopt`) keeps the feed at
    /// or below it, so a stage that raises feeds cannot undo the rule. A
    /// stage that rebuilds a move from others keeps the cap: the arc fit
    /// and the segment merge join only moves with the same cap.
    pub feed_cap: Option<f64>,
}

/// The derived form, except that `feed_cap` prints only when it is set. The
/// test fingerprints (`tests/common/fingerprint.rs` and three local copies)
/// hash this text, so a move with no cap prints exactly what it printed
/// before the field existed, and every pinned hash stays valid.
impl std::fmt::Debug for Move {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("Move");
        out.field("target", &self.target)
            .field("move_type", &self.move_type)
            .field("intent", &self.intent);
        if let Some(cap) = self.feed_cap {
            out.field("feed_cap", &cap);
        }
        out.finish()
    }
}

/// Where the material is beside one closed pass, relative to the ring the
/// pass cuts (P6.0c, SAFETY). The op that emits the ring states it, because
/// only the op knows it: Profile Outside cuts round a part (the material is
/// inside its ring), a Pocket wall ring has the wall outside it, and a
/// Pocket island ring has the island inside it.
///
/// The lead-in/out dressup (`dressup::apply_lead_in_out`) reads it from
/// [`crate::trace::produced::Produced::closed_passes`] and puts each lead
/// arc on the air side. It reads the travel direction from the moves, so a
/// pass that a later stage reverses keeps a true statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingMaterial {
    /// The material is inside the ring (a part, or an island).
    Inside,
    /// The material is outside the ring (a pocket wall, or a hole wall).
    Outside,
    /// The tool cuts on the line, and both sides are material (Trace
    /// compensation None). No lead arc is safe: the pass keeps its plunge.
    BothSides,
    /// The op does not state the side. Only a surface op may write this:
    /// the dressup's surface probe lifts each lead sample onto the model,
    /// so the side does not decide a gouge there. Without a probe, the
    /// pass keeps its plunge. Waterline and Steep and Shallow write it.
    NotStated,
}

/// The stated material side of one closed pass, keyed by the pass's plunge
/// target (P6.0c). The key is positional, as
/// [`crate::trace::produced::Produced::planner_engagement`] is: a dressup
/// that moves whole passes keeps the plunge target, so the key holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClosedPassSide {
    /// The plunge target: the first point of the ring.
    pub start: P3,
    /// Where the material is, relative to the ring.
    pub material: RingMaterial,
}

/// One closed ring and the material side its op states (P6.0c). Pocket and
/// Chamfer carry their rings in this form from `prepare` to the emit,
/// because the side differs between a wall ring and an island or hole ring.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialRing {
    pub points: Vec<P2>,
    pub material: RingMaterial,
}

/// A toolpath and the stated side of each closed pass in it (P6.0c). Every
/// 2.5D kernel that emits a closed pass returns this, and the Layered
/// runner moves [`Self::closed_passes`] into
/// [`crate::trace::produced::Produced::closed_passes`].
#[derive(Debug, Clone)]
pub struct SidedToolpath {
    pub toolpath: Toolpath,
    pub closed_passes: Vec<ClosedPassSide>,
}

impl SidedToolpath {
    /// An empty toolpath with no pass.
    #[must_use]
    pub fn new() -> Self {
        Self {
            toolpath: Toolpath::new(),
            closed_passes: Vec::new(),
        }
    }

    /// `toolpath` from an op that emits no closed pass with a stated side
    /// (a raster, a facing pass, a surface op). The lead dressup gives
    /// such a pass a lead only under a surface probe.
    #[must_use]
    pub fn without_closed_passes(toolpath: Toolpath) -> Self {
        Self {
            toolpath,
            closed_passes: Vec::new(),
        }
    }

    /// Emit one closed pass round `points` with the stated `material`
    /// ([`Toolpath::emit_closed_contour_with_intent`]) and keep its side.
    pub fn emit_closed_pass(
        &mut self,
        points: &[P3],
        moves: ClosedPassMoves,
        material: RingMaterial,
    ) {
        if let Some(side) = self.toolpath.emit_closed_contour_with_intent(
            points,
            moves.safe_z,
            moves.feed,
            moves.plunge,
            moves.body_intent,
            material,
        ) {
            self.closed_passes.push(side);
        }
    }

    /// Append `other` after this toolpath.
    pub fn append(&mut self, other: SidedToolpath) {
        self.toolpath.moves.extend(other.toolpath.moves);
        self.closed_passes.extend(other.closed_passes);
    }
}

impl Default for SidedToolpath {
    fn default() -> Self {
        Self::new()
    }
}

/// The heights, feeds and body intent of one closed pass
/// ([`SidedToolpath::emit_closed_pass`]).
#[derive(Debug, Clone, Copy)]
pub struct ClosedPassMoves {
    pub safe_z: f64,
    pub feed: f64,
    pub plunge: f64,
    pub body_intent: MoveIntent,
}

/// A complete toolpath: a sequence of moves.
#[derive(Debug, Clone, Default)]
pub struct Toolpath {
    pub moves: Vec<Move>,
}

impl Toolpath {
    pub fn new() -> Self {
        Self { moves: Vec::new() }
    }

    pub fn rapid_to(&mut self, target: P3) {
        self.rapid_to_with_intent(target, MoveIntent::Unknown);
    }

    pub fn feed_to(&mut self, target: P3, feed_rate: f64) {
        self.feed_to_with_intent(target, feed_rate, MoveIntent::Unknown);
    }

    pub fn arc_cw_to(&mut self, target: P3, i: f64, j: f64, feed_rate: f64) {
        self.arc_cw_to_with_intent(target, i, j, feed_rate, MoveIntent::Unknown);
    }

    pub fn arc_ccw_to(&mut self, target: P3, i: f64, j: f64, feed_rate: f64) {
        self.arc_ccw_to_with_intent(target, i, j, feed_rate, MoveIntent::Unknown);
    }

    pub fn rapid_to_with_intent(&mut self, target: P3, intent: MoveIntent) {
        self.moves.push(Move {
            target,
            move_type: MoveType::Rapid,
            intent,
            feed_cap: None,
        });
    }

    pub fn feed_to_with_intent(&mut self, target: P3, feed_rate: f64, intent: MoveIntent) {
        self.moves.push(Move {
            target,
            move_type: MoveType::Linear { feed_rate },
            intent,
            feed_cap: None,
        });
    }

    pub fn arc_cw_to_with_intent(
        &mut self,
        target: P3,
        i: f64,
        j: f64,
        feed_rate: f64,
        intent: MoveIntent,
    ) {
        self.moves.push(Move {
            target,
            move_type: MoveType::ArcCW { i, j, feed_rate },
            intent,
            feed_cap: None,
        });
    }

    pub fn arc_ccw_to_with_intent(
        &mut self,
        target: P3,
        i: f64,
        j: f64,
        feed_rate: f64,
        intent: MoveIntent,
    ) {
        self.moves.push(Move {
            target,
            move_type: MoveType::ArcCCW { i, j, feed_rate },
            intent,
            feed_cap: None,
        });
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    pub fn total_cutting_distance(&self) -> f64 {
        let mut dist = 0.0;
        for i in 1..self.moves.len() {
            match self.moves[i].move_type {
                MoveType::Linear { .. } | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                    // The path the tool travels: an arc at its arc length
                    // (G-ARCFEED).
                    dist += crate::machine::kinematics::move_length(
                        &self.moves[i - 1].target,
                        &self.moves[i].target,
                        self.moves[i].move_type,
                    );
                }
                MoveType::Rapid => {}
            }
        }
        dist
    }

    /// Emit rapid→plunge→feed→retract for a 3D path.
    ///
    /// For an empty path, this is a no-op. For a single point, emits
    /// rapid+plunge+retract only (no feed moves).
    ///
    /// Default intents are `Unknown` for all emitted moves. Generators
    /// that know the operation kind should call `emit_path_segment_with_intent`
    /// instead so the simulator can disambiguate plunge entries, cut
    /// bodies, and retracts.
    pub fn emit_path_segment(
        &mut self,
        path: &[P3],
        safe_z: f64,
        feed_rate: f64,
        plunge_rate: f64,
    ) {
        self.emit_path_segment_with_intent(
            path,
            safe_z,
            feed_rate,
            plunge_rate,
            MoveIntent::Unknown,
        );
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Emit rapid(Linking)→plunge(EntryPlunge)→feed(`body_intent`)→rapid(Retract)
    /// for a 3D path.
    ///
    /// `body_intent` tags the feed segments along the path body
    /// (typically `ClearingCut` or `FinishingCut`). The lead-in plunge is
    /// tagged `EntryPlunge` and the lead-out lift is tagged `Retract`,
    /// regardless of `body_intent`.
    ///
    /// Entry-descent optimization (rapid down to just above the input
    /// stock's ceiling before plunging the remainder) is NOT done here —
    /// generators have no view of the actual input stock, only of mesh
    /// surfaces, which understate remaining material on rest-machining
    /// ops. See [`crate::dressup::optimize_entry_descents`], a post-pass
    /// that runs after generation with the real stock in scope.
    pub fn emit_path_segment_with_intent(
        &mut self,
        path: &[P3],
        safe_z: f64,
        feed_rate: f64,
        plunge_rate: f64,
        body_intent: MoveIntent,
    ) {
        if path.is_empty() {
            return;
        }
        self.rapid_to_with_intent(P3::new(path[0].x, path[0].y, safe_z), MoveIntent::Linking);
        self.feed_to_with_intent(path[0], plunge_rate, MoveIntent::EntryPlunge);
        for p in path.iter().skip(1) {
            self.feed_to_with_intent(*p, feed_rate, body_intent);
        }
        if let Some(last) = path.last() {
            self.rapid_to_with_intent(P3::new(last.x, last.y, safe_z), MoveIntent::Retract);
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    /// Emit rapid(Linking)→plunge(EntryPlunge)→feed(`body_intent`)→close→rapid(Retract)
    /// for a closed contour loop (e.g. waterline bands, steep/shallow boundaries).
    ///
    /// `points` are the ordered loop vertices, already carrying Z. The tool
    /// rapids to `safe_z` above `points[0]`, plunges to `points[0]` at
    /// `plunge`, feeds the remaining points at `feed` tagged `body_intent`,
    /// then feeds back to `points[0]` to close the loop — that closing move
    /// is part of the body and also carries `body_intent` — before
    /// retracting to `safe_z`. Loops shorter than 3 points are a no-op (not
    /// enough vertices to form a closed shape).
    ///
    /// Follow-up (tracker `planning/finishing_stack_review_2026-07.md` P1.4):
    /// climb/conventional loop-direction orientation should eventually live
    /// here too, instead of each caller pre-ordering (or not ordering, per
    /// ramp_finish's naive segment-reversal) its own points.
    ///
    /// Entry-descent optimization is NOT done here — see
    /// [`Toolpath::emit_path_segment_with_intent`]'s doc for why that lives
    /// in a post-pass ([`crate::dressup::optimize_entry_descents`]) instead
    /// of inside the emitter.
    ///
    /// P6.0c: `material` states where the material is beside the ring.
    /// Every closed pass states it, so the compiler names each op that
    /// emits one. The return value is the side record of the pass, keyed by
    /// its plunge target, or `None` when nothing is emitted or the side is
    /// [`RingMaterial::NotStated`]. A 2.5D caller keeps it through
    /// [`SidedToolpath::emit_closed_pass`].
    #[must_use]
    pub fn emit_closed_contour_with_intent(
        &mut self,
        points: &[P3],
        safe_z: f64,
        feed: f64,
        plunge: f64,
        body_intent: MoveIntent,
        material: RingMaterial,
    ) -> Option<ClosedPassSide> {
        if points.len() < 3 {
            return None;
        }
        let first = points[0];
        self.rapid_to_with_intent(P3::new(first.x, first.y, safe_z), MoveIntent::Linking);
        self.feed_to_with_intent(first, plunge, MoveIntent::EntryPlunge);
        for pt in &points[1..] {
            self.feed_to_with_intent(*pt, feed, body_intent);
        }
        // Close the loop — part of the body, tagged the same as the other body feeds.
        self.feed_to_with_intent(first, feed, body_intent);
        self.rapid_to_with_intent(P3::new(first.x, first.y, safe_z), MoveIntent::Retract);
        (material != RingMaterial::NotStated).then_some(ClosedPassSide {
            start: first,
            material,
        })
    }

    /// Retract to safe_z if currently below it (0.001mm epsilon).
    pub fn final_retract(&mut self, safe_z: f64) {
        if let Some(last) = self.moves.last()
            && last.target.z < safe_z - 0.001
        {
            self.rapid_to_with_intent(
                P3::new(last.target.x, last.target.y, safe_z),
                MoveIntent::Retract,
            );
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "bounded indexing in algorithmic code"
    )]
    pub fn total_rapid_distance(&self) -> f64 {
        let mut dist = 0.0;
        for i in 1..self.moves.len() {
            if self.moves[i].move_type == MoveType::Rapid {
                let p1 = &self.moves[i - 1].target;
                let p2 = &self.moves[i].target;
                dist += (p2 - p1).norm();
            }
        }
        dist
    }

    /// Sorted unique Z levels in the toolpath, deduplicated with given epsilon.
    pub fn z_levels(&self, epsilon: f64) -> Vec<f64> {
        let mut zs: Vec<f64> = self.moves.iter().map(|m| m.target.z).collect();
        zs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        zs.dedup_by(|a, b| (*a - *b).abs() < epsilon);
        zs
    }

    /// Sorted unique feed rates in the toolpath, deduplicated with given epsilon.
    pub fn feed_rates(&self, epsilon: f64) -> Vec<f64> {
        let mut rates: Vec<f64> = self
            .moves
            .iter()
            .filter_map(|m| match m.move_type {
                MoveType::Linear { feed_rate } => Some(feed_rate),
                MoveType::ArcCW { feed_rate, .. } => Some(feed_rate),
                MoveType::ArcCCW { feed_rate, .. } => Some(feed_rate),
                MoveType::Rapid => None,
            })
            .collect();
        rates.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        rates.dedup_by(|a, b| (*a - *b).abs() < epsilon);
        rates
    }

    /// XYZ bounding box of all move targets: ([min_x, min_y, min_z], [max_x, max_y, max_z]).
    /// Returns zeros for empty toolpaths.
    pub fn bounding_box(&self) -> ([f64; 3], [f64; 3]) {
        if self.moves.is_empty() {
            return ([0.0; 3], [0.0; 3]);
        }
        let mut min = [f64::MAX; 3];
        let mut max = [f64::MIN; 3];
        for m in &self.moves {
            let p = &m.target;
            if p.x < min[0] {
                min[0] = p.x;
            }
            if p.y < min[1] {
                min[1] = p.y;
            }
            if p.z < min[2] {
                min[2] = p.z;
            }
            if p.x > max[0] {
                max[0] = p.x;
            }
            if p.y > max[1] {
                max[1] = p.y;
            }
            if p.z > max[2] {
                max[2] = p.z;
            }
        }
        (min, max)
    }
}

/// Shortest cutting segment worth emitting (mm) — the DEGENERACY floor.
///
/// Not a number anyone chose: it is the coordinate quantum of the coarsest
/// shipped post. `posts/grbl.toml` and `posts/grblhal.toml` both emit XYZ at
/// **3 decimal places** (`linuxcnc.toml` and `mach3.toml` use 4), so a move
/// shorter than 0.001 mm rounds to the SAME coordinate words as the move
/// before it and leaves a literally zero-length `G1` in the program.
/// `steep_shallow_min_segment_pr8d::the_floor_is_the_coarsest_shipped_post_quantum`
/// derives the bound from the shipped post TOMLs rather than restating it, so
/// adding a coarser post is a red test and not a silent regression.
///
/// # What this is NOT
///
/// It is not an accel-friendliness floor. A move must be `F²/(2A)` long for
/// the planner to reach feed `F` — metres, not microns, on a real machine —
/// and that is [`crate::dressup::condition::merge_linear_runs`]'s job: an RDP pass at
/// a caller-chosen conditioning tolerance, run after arc fitting, which
/// collapses whole runs rather than dropping individual points. The two do
/// not overlap and must not be conflated: this one removes output that no
/// controller can express, at a magnitude far below any geometric tolerance;
/// that one trades geometry for speed at a magnitude the caller picks.
pub const MIN_EMITTED_SEGMENT_MM: f64 = 0.001;

/// Drop points that sit closer than `min_segment_mm` to the previously
/// RETAINED point.
///
/// Greedy against the retained point, not the raw predecessor: a run of ten
/// 0.4 µm steps must collapse to one segment, not survive as ten
/// pairwise-close points that each cleared the floor against a moving
/// reference.
///
/// The last point is retained when it clears the floor and dropped when it
/// does not — the path ends up to `min_segment_mm` short of where it would
/// have, which at this magnitude is below the coordinate resolution of every
/// shipped post. `closed` additionally drops a trailing point within the
/// floor of the FIRST, because a closed-contour emitter chords back to the
/// start and that closing move would be the degenerate one.
///
/// Deliberately NOT [`simplify_path_3d`]: RDP drops points by their
/// DEVIATION from a chord, so it removes near-collinear geometry the caller
/// may want and keeps a 0.9 µm step that happens to turn a corner. This
/// removes points by their LENGTH, which is the property a controller
/// cannot express.
#[must_use]
pub fn drop_sub_minimum_segments(points: &[P3], min_segment_mm: f64, closed: bool) -> Vec<P3> {
    if points.len() < 2 || min_segment_mm <= 0.0 {
        return points.to_vec();
    }
    let far_enough = |a: &P3, b: &P3| -> bool {
        let (dx, dy, dz) = (b.x - a.x, b.y - a.y, b.z - a.z);
        (dx * dx + dy * dy + dz * dz).sqrt() >= min_segment_mm
    };
    let mut out: Vec<P3> = Vec::with_capacity(points.len());
    for p in points {
        match out.last() {
            None => out.push(*p),
            Some(kept) if far_enough(kept, p) => out.push(*p),
            Some(_) => {}
        }
    }
    if closed && out.len() > 2 {
        let closes_degenerately = match (out.first(), out.last()) {
            (Some(first), Some(last)) => !far_enough(last, first),
            _ => false,
        };
        if closes_degenerately {
            out.pop();
        }
    }
    out
}

/// Simplify a 3D path using Douglas-Peucker with cross-product distance.
///
/// Removes points that deviate less than `tolerance` from the line between
/// their neighbors. Uses 3D perpendicular distance via cross product for
/// accurate distance computation on slopes.
pub fn simplify_path_3d(points: &[P3], tolerance: f64) -> Vec<P3> {
    let keep = simplify_path_3d_keep_mask(points, tolerance);
    points
        .iter()
        .zip(keep.iter())
        .filter(|&(_, &k)| k)
        .map(|(p, _)| *p)
        .collect()
}

/// Douglas-Peucker keep-mask: `result[i] == true` iff point `i` is retained by
/// [`simplify_path_3d`]. Exposed so toolpath-conditioning passes can map the
/// retained points back to their source moves (for feed/intent) rather than
/// re-matching by coordinate.
///
/// Iterative stack-based implementation avoids per-recursion Vec allocations.
#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub fn simplify_path_3d_keep_mask(points: &[P3], tolerance: f64) -> Vec<bool> {
    let n = points.len();
    if n <= 2 {
        return vec![true; n];
    }

    // Mark which points to keep. First and last are always kept.
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;

    // Explicit stack of (start, end) index ranges to process.
    let mut stack = Vec::with_capacity(16);
    stack.push((0usize, n - 1));

    while let Some((start, end)) = stack.pop() {
        if end - start < 2 {
            continue;
        }

        let first = points[start];
        let last = points[end];
        let dx = last.x - first.x;
        let dy = last.y - first.y;
        let dz = last.z - first.z;
        let seg_len = (dx * dx + dy * dy + dz * dz).sqrt();

        if seg_len < 1e-10 {
            // Closed-loop case: first ≈ last, so the line first→last is
            // degenerate and RDP's perpendicular-distance metric is
            // undefined. Continuing here would mean the loop's interior
            // points are never even considered for keeping — collapsing
            // any closed perimeter path to just its endpoints (a no-op
            // feed). This was a real bug for callers like the AgentSearch
            // perimeter sweep where the input is a closed offset polygon.
            //
            // Recovery: pick the point furthest from `first` by raw
            // Euclidean distance, keep it, and recurse on each half.
            // Each half then has a non-degenerate baseline so RDP works
            // normally.
            let mut max_eu = 0.0;
            let mut max_idx = start;
            for (i, p) in points
                .iter()
                .enumerate()
                .skip(start + 1)
                .take(end - start - 1)
            {
                let vx = p.x - first.x;
                let vy = p.y - first.y;
                let vz = p.z - first.z;
                let d = (vx * vx + vy * vy + vz * vz).sqrt();
                if d > max_eu {
                    max_eu = d;
                    max_idx = i;
                }
            }
            if max_eu > tolerance {
                keep[max_idx] = true;
                stack.push((start, max_idx));
                stack.push((max_idx, end));
            }
            continue;
        }

        let mut max_dist = 0.0;
        let mut max_idx = start;

        for (i, p) in points
            .iter()
            .enumerate()
            .skip(start + 1)
            .take(end - start - 1)
        {
            let vx = p.x - first.x;
            let vy = p.y - first.y;
            let vz = p.z - first.z;
            let cx = vy * dz - vz * dy;
            let cy = vz * dx - vx * dz;
            let cz = vx * dy - vy * dx;
            let dist = (cx * cx + cy * cy + cz * cz).sqrt() / seg_len;
            if dist > max_dist {
                max_dist = dist;
                max_idx = i;
            }
        }

        if max_dist > tolerance {
            keep[max_idx] = true;
            stack.push((start, max_idx));
            stack.push((max_idx, end));
        }
    }

    keep
}

/// Convert a drop-cutter grid into a zigzag raster toolpath.
///
/// When `min_z` is `Some(z)`, contiguous segments where every point is
/// clamped at `z` (zero engagement) are skipped rather than emitted as
/// flat passes.
///
/// `boundary_regions` (P2.3): when `Some`, points outside every region are
/// treated exactly like `min_z`-clamped points — folded into the same
/// per-point engagement check, excluded from their row's cutting segments
/// (retract-traverse-plunge between runs, same as a `min_z` gap). `None`
/// reproduces today's behavior byte-for-byte, including the unpartitioned
/// whole-row fast path when `min_z` is also `None`.
pub fn raster_toolpath_from_grid(
    grid: &DropCutterGrid,
    feed_rate: f64,
    plunge_rate: f64,
    safe_z: f64,
    min_z: Option<f64>,
    boundary_regions: Option<&RegionSet<'_>>,
) -> Toolpath {
    let mut tp = Toolpath::new();

    if grid.points.is_empty() {
        return tp;
    }

    /// Epsilon for detecting min_z-clamped points.
    const CLAMP_EPS: f64 = 0.001;

    // P2.f Task 3 (serpentine): in the segmented branch, a segment's
    // retract is DEFERRED until the next segment is known — when that
    // segment starts within one grid-cell diagonal of where the tool
    // already sits, the tool stays down and feeds there directly (the
    // same surface chord an unclipped zigzag would cut at a row
    // turnaround) instead of retract → rapid → replunge. Pre-fix, a
    // region-clipped raster paid that full cycle at EVERY row (wanaka
    // unified op: 489 s of entry plunges vs the all-over raster's 57 s).
    // The one-diagonal threshold is also the gap guard: segments split by
    // an excluded/clamped point are ≥ two steps apart, so links can never
    // bridge a min_z hole or leave the boundary regions by more than the
    // sub-cell slack the regions' conditioning margin already absorbs.
    let link_max = (grid.x_step.hypot(grid.y_step)) * 1.05;
    let mut down_at: Option<P3> = None;

    for row in 0..grid.rows {
        if grid.cols == 0 {
            continue;
        }
        // Zigzag: even rows go left-to-right, odd rows go right-to-left
        let reverse = row % 2 != 0;
        let col_at = |i: usize| -> usize { if reverse { grid.cols - 1 - i } else { i } };

        // When min_z filtering or a boundary-region set is active, partition
        // the row into segments where every point clears the min_z clamp
        // (when given) AND sits inside a boundary region (when given).
        if min_z.is_some() || boundary_regions.is_some() {
            let mut segments: Vec<(usize, usize)> = Vec::new();
            let mut seg_start: Option<usize> = None;
            for i in 0..grid.cols {
                let col = col_at(i);
                let pt = grid.get(row, col);
                let z_ok = min_z.is_none_or(|clamp_z| pt.z > clamp_z + CLAMP_EPS);
                let region_ok =
                    boundary_regions.is_none_or(|regions| regions.contains(&P2::new(pt.x, pt.y)));
                let engaging = z_ok && region_ok;
                if engaging {
                    if seg_start.is_none() {
                        seg_start = Some(i);
                    }
                } else if let Some(start) = seg_start.take() {
                    segments.push((start, i - 1));
                }
            }
            if let Some(start) = seg_start {
                segments.push((start, grid.cols - 1));
            }

            // Do NOT merge across gaps: gap points are clamped at min_z or
            // outside every boundary region, so cutting through them would
            // either plunge the tool to the floor or cross outside the
            // machining boundary. Each contiguous engaging run must be its
            // own pass; runs farther apart than one cell diagonal get a
            // retract-traverse-plunge cycle, adjacent-row runs serpentine
            // (see `link_max` above).
            for &(seg_s, seg_e) in &segments {
                let first_col = col_at(seg_s);
                let first_pt = grid.get(row, first_col);

                let linked = down_at.is_some_and(|prev| {
                    (first_pt.x - prev.x).hypot(first_pt.y - prev.y) <= link_max
                });
                if linked {
                    // Stay down: one surface chord, same class as an
                    // unclipped zigzag's row turnaround.
                    tp.feed_to_with_intent(
                        first_pt.position(),
                        feed_rate,
                        MoveIntent::FinishingCut,
                    );
                } else {
                    if let Some(prev) = down_at.take() {
                        tp.rapid_to_with_intent(
                            P3::new(prev.x, prev.y, safe_z),
                            MoveIntent::Retract,
                        );
                    }
                    tp.rapid_to_with_intent(
                        P3::new(first_pt.x, first_pt.y, safe_z),
                        MoveIntent::Linking,
                    );
                    tp.feed_to_with_intent(
                        first_pt.position(),
                        plunge_rate,
                        MoveIntent::EntryPlunge,
                    );
                }

                for i in (seg_s + 1)..=seg_e {
                    let col = col_at(i);
                    let pt = grid.get(row, col);
                    tp.feed_to_with_intent(pt.position(), feed_rate, MoveIntent::FinishingCut);
                }

                let last_col = col_at(seg_e);
                let last_pt = grid.get(row, last_col);
                down_at = Some(last_pt.position());
            }
        } else {
            // No min_z filtering and no boundary regions — emit the entire row
            let first_col = col_at(0);
            let first_pt = grid.get(row, first_col);
            tp.rapid_to_with_intent(P3::new(first_pt.x, first_pt.y, safe_z), MoveIntent::Linking);
            tp.feed_to_with_intent(first_pt.position(), plunge_rate, MoveIntent::EntryPlunge);

            for i in 1..grid.cols {
                let col = col_at(i);
                let cl = grid.get(row, col);
                tp.feed_to_with_intent(cl.position(), feed_rate, MoveIntent::FinishingCut);
            }

            let last_col = col_at(grid.cols - 1);
            let last_pt = grid.get(row, last_col);
            tp.rapid_to_with_intent(P3::new(last_pt.x, last_pt.y, safe_z), MoveIntent::Retract);
        }
    }

    // Flush the segmented branch's deferred final retract.
    if let Some(prev) = down_at {
        tp.rapid_to_with_intent(P3::new(prev.x, prev.y, safe_z), MoveIntent::Retract);
    }

    tp
}

/// Convert a drop-cutter grid into a zigzag raster toolpath with slope filtering.
///
/// Points whose slope angle (from `slope_angles`) falls outside the range
/// `[slope_from, slope_to]` are skipped. Each row is partitioned into
/// contiguous in-range segments. Small gaps (≤ 3 grid steps) between
/// segments are bridged by cutting through them at the surface Z rather
/// than retracting. Retracts happen only between truly distant segments,
/// always at the last cutting point's XY position.
///
/// When `min_z` is `Some(z)`, points clamped at that Z (zero engagement)
/// are also treated as excluded.
///
/// `boundary_regions` (P2.3): when `Some`, points outside every region are
/// also treated as excluded, AND — like a `min_z` clamp, unlike a bare
/// slope exclusion — block bridging: a gap can be bridged only when every
/// point in it stays inside the machining boundary, so the tool never rides
/// the surface across an excluded island. `None` reproduces today's
/// behavior byte-for-byte.
///
/// Cutting moves along the row body are tagged `body_intent` (rather than
/// the default `MoveIntent::Unknown` a plain `feed_to` would leave them
/// with), so downstream engagement/air-cut metrics can distinguish this
/// pass's cuts from retracts and other move kinds.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input that the callers supply"
)]
pub fn raster_toolpath_from_grid_with_slope_filter(
    grid: &DropCutterGrid,
    slope_angles: &[f64],
    slope_from: f64,
    slope_to: f64,
    feed_rate: f64,
    plunge_rate: f64,
    safe_z: f64,
    min_z: Option<f64>,
    body_intent: MoveIntent,
    boundary_regions: Option<&RegionSet<'_>>,
) -> Toolpath {
    let mut tp = Toolpath::new();

    if grid.points.is_empty() {
        return tp;
    }

    // Maximum gap (in grid steps) to bridge by cutting through excluded
    // points rather than retracting. Keeps rapids low at slope boundaries
    // where the angle oscillates around the threshold.
    const MAX_BRIDGE_GAP: usize = 3;
    const CLAMP_EPS: f64 = 0.001;

    for row in 0..grid.rows {
        if grid.cols == 0 {
            continue;
        }
        // Zigzag: even rows go left-to-right, odd rows go right-to-left
        let reverse = row % 2 != 0;
        let col_at = |i: usize| -> usize { if reverse { grid.cols - 1 - i } else { i } };

        // Phase 1: Find contiguous in-range segments for this row.
        // A point is "in-range" if its slope is within [slope_from, slope_to],
        // it is not clamped at min_z (i.e. it actually engages the surface),
        // and (when a boundary-region set is given) it sits inside a region.
        // Track clamped cells separately — bridging across slope-only gaps is
        // safe (the tool rides the surface through the gap), but bridging
        // across clamped OR region-excluded gaps would dive the tool to the
        // min_z floor or cut outside the machining boundary.
        let mut clamped = vec![false; grid.cols];
        let mut in_range = vec![false; grid.cols];
        for (i, (is_clamped, is_in_range)) in
            clamped.iter_mut().zip(in_range.iter_mut()).enumerate()
        {
            let col = col_at(i);
            let idx = row * grid.cols + col;
            let slope_ok = slope_angles
                .get(idx)
                .is_none_or(|&angle| angle >= slope_from && angle <= slope_to);
            let pt = grid.get(row, col);
            let z_ok = min_z.is_none_or(|clamp_z| pt.z > clamp_z + CLAMP_EPS);
            let region_ok =
                boundary_regions.is_none_or(|regions| regions.contains(&P2::new(pt.x, pt.y)));
            *is_clamped = !z_ok || !region_ok;
            *is_in_range = slope_ok && z_ok && region_ok;
        }
        let segments = crate::geometry::point_runs::split_run_ranges(&in_range, |_, &keep| keep, 1);

        // Phase 2: Merge segments separated by small *slope-only* gaps.
        // Any gap containing a clamped point prevents the merge (cutting
        // through it would plunge to the min_z floor).
        let merged = merge_segments_skip_clamped(&segments, MAX_BRIDGE_GAP, &clamped);

        // Phase 3: Emit toolpath for each merged segment.
        for &(seg_s, seg_e) in &merged {
            let first_col = col_at(seg_s);
            let first_pt = grid.get(row, first_col);

            // Rapid to segment start at safe Z, then plunge
            tp.rapid_to_with_intent(P3::new(first_pt.x, first_pt.y, safe_z), MoveIntent::Linking);
            tp.feed_to_with_intent(first_pt.position(), plunge_rate, MoveIntent::EntryPlunge);

            // Feed through all points in segment (including bridged gaps)
            for i in (seg_s + 1)..=seg_e {
                let col = col_at(i);
                let pt = grid.get(row, col);
                tp.feed_to_with_intent(pt.position(), feed_rate, body_intent);
            }

            // Retract at the last cutting point (vertical, no diagonal)
            let last_col = col_at(seg_e);
            let last_pt = grid.get(row, last_col);
            tp.rapid_to_with_intent(P3::new(last_pt.x, last_pt.y, safe_z), MoveIntent::Retract);
        }
    }

    tp
}

/// Merge segments separated by short gaps, but never merge across a gap that
/// contains any clamped point — cutting through clamped points would dive
/// the tool to the min_z floor.
#[expect(
    clippy::indexing_slicing,
    reason = "first element access guarded by is_empty check"
)]
fn merge_segments_skip_clamped(
    segments: &[(usize, usize)],
    max_gap: usize,
    clamped: &[bool],
) -> Vec<(usize, usize)> {
    if segments.is_empty() {
        return Vec::new();
    }
    let mut merged = Vec::with_capacity(segments.len());
    let mut current = segments[0];

    for &(start, end) in segments.iter().skip(1) {
        let gap_clean = (current.1 + 1..start).all(|i| !clamped.get(i).copied().unwrap_or(true));
        if start <= current.1 + max_gap + 1 && gap_clean {
            current.1 = end;
        } else {
            merged.push(current);
            current = (start, end);
        }
    }
    merged.push(current);
    merged
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    /// C38 §15: a move with no feed cap prints the text the derived `Debug`
    /// printed before the field existed, in the plain and the `#` forms, so
    /// every pinned `Debug` fingerprint stays valid. A set cap prints.
    #[test]
    fn a_move_with_no_cap_prints_as_before_the_field() {
        mod before {
            /// The struct as it was before `feed_cap`, with the derive.
            #[derive(Debug)]
            pub struct Move {
                pub target: crate::geo::P3,
                pub move_type: crate::toolpath::MoveType,
                pub intent: crate::toolpath::MoveIntent,
            }
        }
        let move_types = [
            MoveType::Rapid,
            MoveType::Linear { feed_rate: 1234.5 },
            MoveType::ArcCW {
                i: 0.1,
                j: -2.0,
                feed_rate: 800.0,
            },
            MoveType::ArcCCW {
                i: -0.3,
                j: 1.0 / 3.0,
                feed_rate: 600.0,
            },
        ];
        for move_type in move_types {
            let target = P3::new(1.0 / 7.0, -2.5, 1e-17);
            let intent = MoveIntent::ClearingCut;
            let now = Move {
                target,
                move_type,
                intent,
                feed_cap: None,
            };
            let old = before::Move {
                target,
                move_type,
                intent,
            };
            assert_eq!(format!("{now:?}"), format!("{old:?}"));
            assert_eq!(format!("{now:#?}"), format!("{old:#?}"));
            // The two structs hold the same values (and the old fields are read).
            assert!(old.target == now.target && old.move_type == now.move_type);
            assert_eq!(old.intent, now.intent);
            let capped = Move {
                feed_cap: Some(600.0),
                ..now
            };
            assert!(format!("{capped:?}").ends_with(", feed_cap: 600.0 }"));
        }
    }

    #[test]
    fn test_emit_path_segment_basic() {
        let path = vec![
            P3::new(0.0, 0.0, -1.0),
            P3::new(5.0, 0.0, -1.0),
            P3::new(10.0, 0.0, -1.0),
        ];
        let mut tp = Toolpath::new();
        tp.emit_path_segment(&path, 10.0, 1000.0, 500.0);

        // rapid + plunge + 2 feeds + retract = 5 moves
        assert_eq!(
            tp.moves.len(),
            5,
            "Expected 5 moves, got {}",
            tp.moves.len()
        );
        assert_eq!(tp.moves[0].move_type, MoveType::Rapid);
        assert!((tp.moves[0].target.z - 10.0).abs() < 1e-10);
        assert!(
            matches!(tp.moves[1].move_type, MoveType::Linear { feed_rate } if (feed_rate - 500.0).abs() < 1e-10)
        );
        assert!(
            matches!(tp.moves[2].move_type, MoveType::Linear { feed_rate } if (feed_rate - 1000.0).abs() < 1e-10)
        );
        assert!(
            matches!(tp.moves[3].move_type, MoveType::Linear { feed_rate } if (feed_rate - 1000.0).abs() < 1e-10)
        );
        assert_eq!(tp.moves[4].move_type, MoveType::Rapid);
        assert!((tp.moves[4].target.z - 10.0).abs() < 1e-10);
    }

    #[test]
    fn test_emit_path_segment_empty() {
        let mut tp = Toolpath::new();
        tp.emit_path_segment(&[], 10.0, 1000.0, 500.0);
        assert!(tp.moves.is_empty());
    }

    #[test]
    fn test_emit_path_segment_single_point() {
        let path = vec![P3::new(5.0, 5.0, -2.0)];
        let mut tp = Toolpath::new();
        tp.emit_path_segment(&path, 10.0, 1000.0, 500.0);

        // rapid + plunge + retract = 3 moves
        assert_eq!(tp.moves.len(), 3);
        assert_eq!(tp.moves[0].move_type, MoveType::Rapid);
        assert!(matches!(tp.moves[1].move_type, MoveType::Linear { .. }));
        assert_eq!(tp.moves[2].move_type, MoveType::Rapid);
    }

    #[test]
    fn test_emit_closed_contour_basic() {
        let loop_pts = vec![
            P3::new(0.0, 0.0, -2.0),
            P3::new(10.0, 0.0, -2.0),
            P3::new(10.0, 10.0, -2.0),
            P3::new(0.0, 10.0, -2.0),
        ];
        let mut tp = Toolpath::new();
        let side = tp.emit_closed_contour_with_intent(
            &loop_pts,
            25.0,
            1000.0,
            500.0,
            MoveIntent::FinishingCut,
            RingMaterial::Inside,
        );
        assert_eq!(
            side,
            Some(ClosedPassSide {
                start: loop_pts[0],
                material: RingMaterial::Inside,
            }),
            "the pass keeps its stated side, keyed by its plunge target"
        );

        // rapid(above first) + plunge(first) + 3 feeds(remaining) + 1 feed(close back
        // to first) + rapid(retract) = 7 moves.
        assert_eq!(tp.moves.len(), 7, "moves: {:?}", tp.moves);

        assert_eq!(tp.moves[0].move_type, MoveType::Rapid);
        assert_eq!(tp.moves[0].intent, MoveIntent::Linking);
        assert!((tp.moves[0].target.x - loop_pts[0].x).abs() < 1e-10);
        assert!((tp.moves[0].target.y - loop_pts[0].y).abs() < 1e-10);
        assert!((tp.moves[0].target.z - 25.0).abs() < 1e-10);

        assert!(
            matches!(tp.moves[1].move_type, MoveType::Linear { feed_rate } if (feed_rate - 500.0).abs() < 1e-10)
        );
        assert_eq!(tp.moves[1].intent, MoveIntent::EntryPlunge);
        assert!((tp.moves[1].target.z - loop_pts[0].z).abs() < 1e-10);

        // Body feeds (points[1..]) tagged with body_intent.
        for m in &tp.moves[2..5] {
            assert!(
                matches!(m.move_type, MoveType::Linear { feed_rate } if (feed_rate - 1000.0).abs() < 1e-10)
            );
            assert_eq!(m.intent, MoveIntent::FinishingCut);
        }
        assert!((tp.moves[2].target.x - loop_pts[1].x).abs() < 1e-10);
        assert!((tp.moves[3].target.x - loop_pts[2].x).abs() < 1e-10);
        assert!((tp.moves[4].target.x - loop_pts[3].x).abs() < 1e-10);

        // Closing move back to the first point — still body_intent.
        assert!(
            matches!(tp.moves[5].move_type, MoveType::Linear { feed_rate } if (feed_rate - 1000.0).abs() < 1e-10)
        );
        assert_eq!(tp.moves[5].intent, MoveIntent::FinishingCut);
        assert!((tp.moves[5].target.x - loop_pts[0].x).abs() < 1e-10);
        assert!((tp.moves[5].target.y - loop_pts[0].y).abs() < 1e-10);

        // Retract.
        assert_eq!(tp.moves[6].move_type, MoveType::Rapid);
        assert_eq!(tp.moves[6].intent, MoveIntent::Retract);
        assert!((tp.moves[6].target.z - 25.0).abs() < 1e-10);
    }

    #[test]
    fn test_emit_closed_contour_too_few_points_is_noop() {
        let mut tp = Toolpath::new();
        let side = tp.emit_closed_contour_with_intent(
            &[P3::new(0.0, 0.0, -1.0), P3::new(1.0, 0.0, -1.0)],
            10.0,
            1000.0,
            500.0,
            MoveIntent::FinishingCut,
            RingMaterial::Inside,
        );
        assert!(tp.moves.is_empty(), "fewer than 3 points must emit nothing");
        assert_eq!(side, None, "no pass, no side");

        let mut tp_empty = Toolpath::new();
        let side = tp_empty.emit_closed_contour_with_intent(
            &[],
            10.0,
            1000.0,
            500.0,
            MoveIntent::ClearingCut,
            RingMaterial::Outside,
        );
        assert!(tp_empty.moves.is_empty());
        assert_eq!(side, None);
    }

    #[test]
    fn test_final_retract_below() {
        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(5.0, 5.0, -3.0), 1000.0);
        tp.final_retract(10.0);
        assert_eq!(tp.moves.len(), 2);
        assert_eq!(tp.moves[1].move_type, MoveType::Rapid);
        assert!((tp.moves[1].target.z - 10.0).abs() < 1e-10);
    }

    #[test]
    fn emit_path_segment_with_intent_tags_each_phase() {
        let path = vec![
            P3::new(0.0, 0.0, -1.0),
            P3::new(5.0, 0.0, -1.0),
            P3::new(10.0, 0.0, -1.0),
        ];
        let mut tp = Toolpath::new();
        tp.emit_path_segment_with_intent(&path, 10.0, 1000.0, 500.0, MoveIntent::ClearingCut);

        // rapid(Linking) + plunge(EntryPlunge) + feed(ClearingCut) + feed(ClearingCut) + rapid(Retract)
        assert_eq!(tp.moves.len(), 5);
        assert_eq!(tp.moves[0].intent, MoveIntent::Linking);
        assert_eq!(tp.moves[1].intent, MoveIntent::EntryPlunge);
        assert_eq!(tp.moves[2].intent, MoveIntent::ClearingCut);
        assert_eq!(tp.moves[3].intent, MoveIntent::ClearingCut);
        assert_eq!(tp.moves[4].intent, MoveIntent::Retract);
    }

    #[test]
    fn emit_path_segment_default_tags_bookends_leaves_body_unknown() {
        // Non-intent-aware callers (legacy generators) still benefit from
        // the bookend tags — the lead-in plunge is `EntryPlunge` and the
        // lead-out lift is `Retract`. Only the cut body is `Unknown` until
        // the caller is migrated, because we don't know whether it's
        // clearing or finishing without that info. The Retract tag is the
        // load-bearing piece — it makes the simulator's retract-feed
        // reclassification work even for legacy generators.
        let path = vec![
            P3::new(0.0, 0.0, -1.0),
            P3::new(5.0, 0.0, -1.0),
            P3::new(10.0, 0.0, -1.0),
        ];
        let mut tp = Toolpath::new();
        tp.emit_path_segment(&path, 10.0, 1000.0, 500.0);
        assert_eq!(tp.moves[0].intent, MoveIntent::Linking);
        assert_eq!(tp.moves[1].intent, MoveIntent::EntryPlunge);
        // Body moves keep the caller-supplied intent (Unknown for legacy).
        assert_eq!(tp.moves[2].intent, MoveIntent::Unknown);
        assert_eq!(tp.moves[3].intent, MoveIntent::Unknown);
        assert_eq!(tp.moves[4].intent, MoveIntent::Retract);
    }

    #[test]
    fn final_retract_tags_intent() {
        let mut tp = Toolpath::new();
        tp.feed_to(P3::new(5.0, 5.0, -3.0), 1000.0);
        tp.final_retract(10.0);
        assert_eq!(tp.moves[1].intent, MoveIntent::Retract);
    }

    #[test]
    fn test_final_retract_already_safe() {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(5.0, 5.0, 10.0));
        tp.final_retract(10.0);
        // No retract added since we're already at safe_z
        assert_eq!(tp.moves.len(), 1);
    }

    #[test]
    fn test_simplify_path_3d_collinear() {
        let path = vec![
            P3::new(0.0, 0.0, 0.0),
            P3::new(1.0, 0.0, 0.0),
            P3::new(2.0, 0.0, 0.0),
            P3::new(3.0, 0.0, 0.0),
        ];
        let simplified = simplify_path_3d(&path, 0.01);
        assert_eq!(simplified.len(), 2, "Collinear points should reduce to 2");
    }

    #[test]
    fn test_simplify_path_3d_preserves_corners() {
        let path = vec![
            P3::new(0.0, 0.0, 0.0),
            P3::new(5.0, 5.0, 5.0),
            P3::new(10.0, 0.0, 0.0),
        ];
        let simplified = simplify_path_3d(&path, 0.01);
        assert_eq!(simplified.len(), 3, "Corner should be preserved");
    }

    /// Closed-loop input (e.g. a closed perimeter from `parallel_offset`)
    /// must NOT collapse to its endpoints. The original RDP bailed out
    /// when first==last because the perpendicular-distance metric is
    /// undefined for a zero-length baseline; that meant any closed input
    /// became a 2-point no-op feed. This test guards the recovery: the
    /// function picks the furthest-by-Euclidean-distance interior point,
    /// splits the loop, and recurses normally on each half.
    #[test]
    fn test_simplify_path_3d_closed_loop_keeps_corners() {
        // Square traced CCW, returning to start (closed loop).
        let path = vec![
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(10.0, 10.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
            P3::new(0.0, 0.0, 0.0), // close the loop
        ];
        let simplified = simplify_path_3d(&path, 0.01);
        // Pre-fix this returned 2 points (just first==last). After the fix:
        // the four corners must be kept (plus the closing duplicate). Some
        // corners may be a hair further than others depending on the split
        // point chosen; assert at least 4 (the corners) are preserved.
        assert!(
            simplified.len() >= 4,
            "Closed-loop simplify should keep corners, got {} points: {:?}",
            simplified.len(),
            simplified
        );
        // Specifically: the far corner (10, 10) — the point with maximum
        // Euclidean distance from the start — must be in the kept set.
        let has_far_corner = simplified
            .iter()
            .any(|p| (p.x - 10.0).abs() < 1e-9 && (p.y - 10.0).abs() < 1e-9);
        assert!(
            has_far_corner,
            "Far corner (10,10) must be preserved in closed-loop simplify"
        );
    }

    /// A near-closed loop (start and end nearly coincident, separated by
    /// `< tolerance`) was already handled correctly by RDP — included here
    /// for symmetry with the closed-loop case so future regressions in
    /// either branch are caught.
    #[test]
    fn test_simplify_path_3d_near_closed_keeps_corners() {
        let path = vec![
            P3::new(0.0, 0.0, 0.0),
            P3::new(10.0, 0.0, 0.0),
            P3::new(10.0, 10.0, 0.0),
            P3::new(0.0, 10.0, 0.0),
            P3::new(0.0, 0.05, 0.0), // 0.05mm gap — RDP works normally
        ];
        let simplified = simplify_path_3d(&path, 0.01);
        assert!(
            simplified.len() >= 4,
            "Near-closed simplify should keep corners, got {} points",
            simplified.len()
        );
    }

    #[test]
    fn test_z_levels() {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        tp.feed_to(P3::new(0.0, 0.0, -3.0), 500.0);
        tp.feed_to(P3::new(10.0, 0.0, -3.0), 1000.0);
        tp.feed_to(P3::new(10.0, 0.0, -6.0), 500.0);
        tp.feed_to(P3::new(20.0, 0.0, -6.0), 1000.0);
        tp.rapid_to(P3::new(20.0, 0.0, 10.0));

        let levels = tp.z_levels(0.001);
        assert_eq!(levels, vec![-6.0, -3.0, 10.0]);
    }

    #[test]
    fn test_feed_rates() {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        tp.feed_to(P3::new(0.0, 0.0, -3.0), 500.0);
        tp.feed_to(P3::new(10.0, 0.0, -3.0), 1000.0);
        tp.feed_to(P3::new(20.0, 0.0, -3.0), 1000.0);
        tp.rapid_to(P3::new(20.0, 0.0, 10.0));

        let rates = tp.feed_rates(0.1);
        assert_eq!(rates, vec![500.0, 1000.0]);
    }

    #[test]
    fn test_bounding_box() {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(-5.0, 2.0, 10.0));
        tp.feed_to(P3::new(15.0, -3.0, -8.0), 1000.0);

        let (min, max) = tp.bounding_box();
        assert!((min[0] - (-5.0)).abs() < 1e-10);
        assert!((min[1] - (-3.0)).abs() < 1e-10);
        assert!((min[2] - (-8.0)).abs() < 1e-10);
        assert!((max[0] - 15.0).abs() < 1e-10);
        assert!((max[1] - 2.0).abs() < 1e-10);
        assert!((max[2] - 10.0).abs() < 1e-10);
    }

    #[test]
    fn test_bounding_box_empty() {
        let tp = Toolpath::new();
        let (min, max) = tp.bounding_box();
        assert_eq!(min, [0.0; 3]);
        assert_eq!(max, [0.0; 3]);
    }

    #[test]
    fn test_toolpath_distances() {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(0.0, 0.0, 10.0));
        tp.rapid_to(P3::new(10.0, 0.0, 10.0)); // rapid 10mm
        tp.feed_to(P3::new(10.0, 0.0, 0.0), 100.0); // feed 10mm
        tp.feed_to(P3::new(20.0, 0.0, 0.0), 100.0); // feed 10mm

        assert!((tp.total_rapid_distance() - 10.0).abs() < 1e-10);
        assert!((tp.total_cutting_distance() - 20.0).abs() < 1e-10);
    }

    // --- slope-filtered raster toolpath tests ---

    fn make_test_grid(
        rows: usize,
        cols: usize,
        z_fn: impl Fn(usize, usize) -> f64,
    ) -> DropCutterGrid {
        use crate::tool::CLPoint;
        let mut points = Vec::with_capacity(rows * cols);
        for row in 0..rows {
            for col in 0..cols {
                let x = col as f64;
                let y = row as f64;
                let z = z_fn(row, col);
                let mut cl = CLPoint::new(x, y);
                cl.z = z;
                cl.contacted = true;
                points.push(cl);
            }
        }
        DropCutterGrid {
            points,
            rows,
            cols,
            u_start: 0.0,
            v_start: 0.0,
            x_step: 1.0,
            y_step: 1.0,
            direction_deg: 0.0,
        }
    }

    #[test]
    fn test_slope_filter_retract_at_last_cut_position() {
        // Grid: 1 row × 10 cols, flat surface at z=0
        let grid = make_test_grid(1, 10, |_, _| 0.0);
        // Slopes: cols 0-4 are steep (45°), cols 5-9 are flat (0°)
        let mut slopes = vec![0.0; 10];
        for slope in &mut slopes[..5] {
            *slope = 45.0;
        }
        let tp = raster_toolpath_from_grid_with_slope_filter(
            &grid,
            &slopes,
            30.0,
            90.0,
            1000.0,
            500.0,
            10.0,
            None,
            MoveIntent::FinishingCut,
            None,
        );
        // Should emit: rapid to (0,0,10) → plunge → feed 1-4 → retract at (4,0,10)
        // The retract should be at x=4 (last in-range col), NOT x=5 (first excluded)
        let retracts: Vec<_> = tp
            .moves
            .iter()
            .filter(|m| m.move_type == MoveType::Rapid && m.target.z > 5.0)
            .collect();
        assert!(!retracts.is_empty());
        let retract = retracts.last().unwrap();
        assert!(
            (retract.target.x - 4.0).abs() < 0.01,
            "Retract should be at x=4 (last cutting col), got x={}",
            retract.target.x
        );
    }

    #[test]
    fn test_slope_filter_bridges_small_gaps() {
        // Grid: 1 row × 20 cols, flat at z=0
        let grid = make_test_grid(1, 20, |_, _| 0.0);
        // Slopes: [steep, steep, flat, steep, steep, ...flat..., steep, steep]
        // Segment 1: cols 0-1 (steep), gap at col 2, segment 2: cols 3-4 (steep)
        // Gap is 1 point → should be bridged
        // Large gap cols 5-16, then segment 3: cols 17-19
        let mut slopes = vec![0.0; 20];
        for &i in &[0, 1, 3, 4, 17, 18, 19] {
            slopes[i] = 60.0;
        }

        let tp = raster_toolpath_from_grid_with_slope_filter(
            &grid,
            &slopes,
            30.0,
            90.0,
            1000.0,
            500.0,
            10.0,
            None,
            MoveIntent::FinishingCut,
            None,
        );

        // Count retract-plunge pairs (rapid moves at safe_z that aren't the first)
        let rapids_at_safe: Vec<_> = tp
            .moves
            .iter()
            .filter(|m| m.move_type == MoveType::Rapid)
            .collect();

        // With bridging: segments (0-4) and (17-19) → 2 segments
        // = 2 rapids to start + 2 retracts = 4 rapid moves
        // Without bridging: segments (0-1), (3-4), (17-19) → 3 segments = 6 rapid moves
        assert_eq!(
            rapids_at_safe.len(),
            4,
            "Small gap should be bridged, expected 4 rapids (2 segments), got {}",
            rapids_at_safe.len()
        );
    }

    #[test]
    fn test_slope_filter_all_excluded_emits_nothing() {
        let grid = make_test_grid(3, 10, |_, _| 0.0);
        let slopes = vec![0.0; 30]; // all flat
        let tp = raster_toolpath_from_grid_with_slope_filter(
            &grid,
            &slopes,
            30.0,
            90.0,
            1000.0,
            500.0,
            10.0,
            None,
            MoveIntent::FinishingCut,
            None,
        );
        assert!(
            tp.moves.is_empty(),
            "All-excluded grid should produce no moves"
        );
    }

    #[test]
    fn test_slope_filter_all_included_matches_unfiltered() {
        let grid = make_test_grid(3, 10, |_, col| col as f64 * 0.5);
        let slopes = vec![45.0; 30]; // all steep
        let tp_filtered = raster_toolpath_from_grid_with_slope_filter(
            &grid,
            &slopes,
            0.0,
            90.0,
            1000.0,
            500.0,
            10.0,
            None,
            MoveIntent::FinishingCut,
            None,
        );
        let tp_unfiltered = raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, None, None);
        assert_eq!(
            tp_filtered.moves.len(),
            tp_unfiltered.moves.len(),
            "All-included slope filter should match unfiltered: {} vs {}",
            tp_filtered.moves.len(),
            tp_unfiltered.moves.len()
        );
    }

    // --- min_z filtering tests ---

    #[test]
    fn test_min_z_reduces_move_count() {
        // Grid: 5 rows × 20 cols. Z values: col 0-4 at z=5 (above clamp),
        // col 5-19 at z=1 (below clamp of z=3).
        let grid = make_test_grid(5, 20, |_, col| if col < 5 { 5.0 } else { 1.0 });

        let tp_no_filter = raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, None, None);
        let tp_with_filter = raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, Some(3.0), None);

        assert!(
            tp_with_filter.moves.len() < tp_no_filter.moves.len(),
            "min_z=3 should reduce move count: {} (filtered) vs {} (unfiltered)",
            tp_with_filter.moves.len(),
            tp_no_filter.moves.len()
        );
        // The filtered version should only machine the first ~5 cols per row
        // plus bridged gap points. Much fewer moves than the full 20 cols.
        assert!(
            tp_with_filter.moves.len() < tp_no_filter.moves.len() / 2,
            "Filtered moves ({}) should be less than half of unfiltered ({})",
            tp_with_filter.moves.len(),
            tp_no_filter.moves.len()
        );
    }

    #[test]
    fn test_min_z_all_clamped_emits_nothing() {
        // All points at z=1, min_z=3 → all clamped → no moves
        let grid = make_test_grid(3, 10, |_, _| 1.0);
        let tp = raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, Some(3.0), None);
        assert!(
            tp.moves.is_empty(),
            "All-clamped grid should produce no moves, got {}",
            tp.moves.len()
        );
    }

    #[test]
    fn test_min_z_none_matches_original() {
        // With min_z=None, should produce same result as before
        let grid = make_test_grid(3, 10, |_, col| col as f64 * 0.5);
        let tp_none = raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, None, None);
        assert!(
            !tp_none.moves.is_empty(),
            "min_z=None should still produce moves"
        );
        // Every row should have rapids + feeds: 3 rows × (2 rapids + cols feeds)
        assert_eq!(
            tp_none.moves.len(),
            3 * (2 + 10), // 3 rows × (rapid + plunge + 9 feeds + retract)
            "Unfiltered should have all moves"
        );
    }

    // ── P2.3: boundary_regions ────────────────────────────────────────

    #[test]
    fn raster_boundary_regions_none_matches_call_without_param() {
        // A region generously covering the whole grid footprint must visit
        // exactly the same surface points in the same zigzag order as the
        // unfiltered fast path. Since the P2.f serpentine, the TRANSITIONS
        // differ by design: the covered (segmented) branch stays down
        // between adjacent rows instead of retract→rapid→replunge, so it
        // carries exactly one entry cycle and one final retract for a
        // fully-connected grid.
        let grid = make_test_grid(3, 10, |_, col| col as f64 * 0.5);
        let tp_none = raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, None, None);

        let covering = crate::polygon::Polygon2::rectangle(-5.0, -5.0, 20.0, 20.0);
        let region_set = crate::geometry::region_set::RegionSet::new(vec![covering]);
        let tp_covered =
            raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, None, Some(&region_set));

        // Same down-position sequence (every move that touches the surface,
        // whatever its intent: plunge targets, cuts, serpentine links).
        let down_positions = |tp: &Toolpath| -> Vec<(f64, f64, f64)> {
            tp.moves
                .iter()
                .filter(|m| matches!(m.move_type, MoveType::Linear { .. }))
                .map(|m| (m.target.x, m.target.y, m.target.z))
                .collect()
        };
        assert_eq!(down_positions(&tp_none), down_positions(&tp_covered));

        // Serpentine contract: one entry cycle, one final retract.
        let entry_count = tp_covered
            .moves
            .iter()
            .filter(|m| m.intent == MoveIntent::EntryPlunge)
            .count();
        let rapid_count = tp_covered
            .moves
            .iter()
            .filter(|m| m.move_type == MoveType::Rapid)
            .count();
        assert_eq!(entry_count, 1, "fully-connected grid must plunge once");
        assert_eq!(
            rapid_count, 2,
            "fully-connected grid must rapid twice (initial link + final retract)"
        );
    }

    #[test]
    fn raster_serpentine_never_bridges_gaps() {
        // A min_z-clamped column splits every row into two segments TWO
        // steps apart — beyond the one-cell-diagonal link threshold, so the
        // serpentine must NOT stay down across the hole: each row's second
        // segment gets its own retract→rapid→replunge cycle.
        let grid = make_test_grid(2, 9, |_, col| if col == 4 { -5.0 } else { 0.0 });
        let tp = raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, Some(-5.0), None);

        // Segment order: r0(c0-3) → GAP → r0(c5-8) → zigzag turnaround →
        // r1(c8-5) → GAP → r1(c3-0). The turnaround (c8,r0 → c8,r1, one
        // y_step) serpentines; both gap crossings (2 steps) must replunge.
        // Entry cycles: initial + 2 gap restarts = 3; serpentine links: 1.
        let entry_count = tp
            .moves
            .iter()
            .filter(|m| m.intent == MoveIntent::EntryPlunge)
            .count();
        assert_eq!(
            entry_count, 3,
            "gap crossings must replunge; only the row turnaround serpentines"
        );
        // No feed move may span the clamped column at cutting depth: every
        // linear move that crosses x=4 while below safe_z must be absent.
        for w in tp.moves.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if matches!(b.move_type, MoveType::Linear { .. }) && b.target.z < 5.0 {
                let (x0, x1) = (a.target.x.min(b.target.x), a.target.x.max(b.target.x));
                assert!(
                    !(x0 < 4.0 - 1e-9 && x1 > 4.0 + 1e-9),
                    "feed move bridges the clamped hole: {:?} -> {:?}",
                    (a.target.x, a.target.y, a.target.z),
                    (b.target.x, b.target.y, b.target.z)
                );
            }
        }
    }

    #[test]
    fn raster_boundary_regions_confines_cuts_to_region() {
        // A region covering only the left half of the grid (cols 0-4 of a
        // 0..9 X range) must exclude the right half's points from every row,
        // the same way a min_z clamp would.
        let grid = make_test_grid(3, 10, |_, _| 0.0);
        let left_half = crate::polygon::Polygon2::rectangle(-1.0, -1.0, 4.5, 3.0);
        let region_set = crate::geometry::region_set::RegionSet::new(vec![left_half]);

        let tp_full = raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, None, None);
        let tp_confined =
            raster_toolpath_from_grid(&grid, 1000.0, 500.0, 10.0, None, Some(&region_set));

        assert!(
            tp_confined.moves.len() < tp_full.moves.len(),
            "confining to the left half should shrink the move count: {} !< {}",
            tp_confined.moves.len(),
            tp_full.moves.len()
        );
        for m in &tp_confined.moves {
            assert!(
                m.target.x <= 4.5 + 1e-9,
                "no cutting/rapid move should reach past the region boundary, got x={}",
                m.target.x
            );
        }
    }

    #[test]
    fn raster_slope_filter_boundary_regions_none_matches_call_without_param() {
        let grid = make_test_grid(1, 10, |_, _| 0.0);
        let slopes = vec![45.0; 10]; // all in-range
        let tp_none = raster_toolpath_from_grid_with_slope_filter(
            &grid,
            &slopes,
            0.0,
            90.0,
            1000.0,
            500.0,
            10.0,
            None,
            MoveIntent::FinishingCut,
            None,
        );

        let covering = crate::polygon::Polygon2::rectangle(-5.0, -5.0, 20.0, 20.0);
        let region_set = crate::geometry::region_set::RegionSet::new(vec![covering]);
        let tp_covered = raster_toolpath_from_grid_with_slope_filter(
            &grid,
            &slopes,
            0.0,
            90.0,
            1000.0,
            500.0,
            10.0,
            None,
            MoveIntent::FinishingCut,
            Some(&region_set),
        );

        assert_eq!(tp_none.moves.len(), tp_covered.moves.len());
        for (a, b) in tp_none.moves.iter().zip(tp_covered.moves.iter()) {
            assert_eq!(a.move_type, b.move_type);
            assert_eq!(a.intent, b.intent);
            assert!((a.target.x - b.target.x).abs() < 1e-9);
            assert!((a.target.y - b.target.y).abs() < 1e-9);
            assert!((a.target.z - b.target.z).abs() < 1e-9);
        }
    }
}
