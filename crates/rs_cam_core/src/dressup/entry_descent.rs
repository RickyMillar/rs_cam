//! Entry-descent step machinery: the ramp and helix emitters and the
//! fold-path walk that plans a ramp along the cut that follows a plunge.
//!
//! Split out of `dressup/mod.rs` (P4). The section's public entry points
//! (`apply_entry`, `optimize_entry_descents*`) stay in the parent.

use crate::compute::tool_config::{NON_CENTRE_CUTTING_TOL_MM, NonCentreCuttingRefusal};
use crate::feeds::entry_rule::descent_feed;
use crate::feeds::{EntryGeometry, EntryRampFeed};
use crate::geo::P3;
use crate::tool::body::CoreZone;
use crate::toolpath::{Move, MoveType, Toolpath};

use super::{ChordLift, EntrySafety, EntrySurfaceProbe, OffMeshEntry, is_plunge};

/// The polyline one entry-lap window is planned along: the plunge's own
/// target, then the cutting moves that continue from it.
///
/// Bounded in points and in arclength. The planner truncates at its own window
/// target (about 1.2 mm at the shipped dials), so reading further is waste,
/// and an unbounded read would walk a whole 90 000-move ring set once per
/// entry.
///
/// G-RAMPCHORD (2026-10-15): an arc move is sampled along the arc, within
/// [`RUN_ARC_CHORD_TOL_MM`] of it. The descent pass runs after the arc fit,
/// so a run built from the move targets alone joined each arc's two ends
/// by its chord. The laps then cut along that chord, off the op's own
/// cutter path and into the part: 3.1 mm under the cap of the W4 rest
/// Waterline fixture.
pub(super) fn upcoming_run(
    followers: &[(P3, MoveType, crate::toolpath::MoveIntent)],
    plunge_index: usize,
) -> Vec<P3> {
    const MAX_POINTS: usize = 256;
    const MAX_ARC_MM: f64 = 5.0;

    let Some(&(first, _, _)) = followers.get(plunge_index) else {
        return Vec::new();
    };
    let mut run = vec![first];
    let mut arc = 0.0_f64;
    let mut prev = first;
    let mut samples = Vec::new();
    for &(target, move_type, _) in followers.iter().skip(plunge_index + 1) {
        let clockwise = match move_type {
            MoveType::Rapid => break,
            MoveType::Linear { .. } => None,
            MoveType::ArcCW { i, j, .. } => Some((i, j, true)),
            MoveType::ArcCCW { i, j, .. } => Some((i, j, false)),
        };
        samples.clear();
        match clockwise {
            None => samples.push(target),
            Some((i, j, cw)) => {
                crate::geometry::arc_util::linearize_arc_into(
                    &mut samples,
                    prev,
                    target,
                    i,
                    j,
                    cw,
                    run_arc_spacing_mm(i.hypot(j)),
                );
                // The first sample is `prev`, which the run already holds.
                if !samples.is_empty() {
                    samples.remove(0);
                }
            }
        }
        for &point in &samples {
            arc += ((point.x - prev.x).powi(2) + (point.y - prev.y).powi(2)).sqrt();
            run.push(point);
            prev = point;
            if run.len() >= MAX_POINTS || arc >= MAX_ARC_MM {
                return run;
            }
        }
    }
    run
}

/// The most a run chord may stand off the arc it samples (mm).
const RUN_ARC_CHORD_TOL_MM: f64 = 0.01;

/// The sample spacing (mm) that keeps a chord of an arc of `radius` within
/// [`RUN_ARC_CHORD_TOL_MM`] of the arc. A chord of length `s` on radius `r`
/// stands `s^2 / (8 r)` off the arc, so `s = sqrt(8 r tol)`. The floor bounds
/// the point count on a tiny radius; the ceiling is the fold walk's spacing.
fn run_arc_spacing_mm(radius: f64) -> f64 {
    (8.0 * radius.max(0.0) * RUN_ARC_CHORD_TOL_MM)
        .sqrt()
        .clamp(0.02, FOLD_ARC_SPACING_MM)
}

#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub(super) fn find_next_xy_direction(moves: &[Move], from_idx: usize) -> (f64, f64) {
    let base = &moves[from_idx].target;
    for m in &moves[from_idx + 1..] {
        let dx = m.target.x - base.x;
        let dy = m.target.y - base.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 0.1 {
            return (dx / dist, dy / dist);
        }
    }
    (1.0, 0.0) // fallback: ramp along X
}

/// How much of the following cut a ramp fold can consume, in mm of XY.
///
/// The fold walks out for half the total ramp length and retraces it, so
/// half is all it can use. An invalid angle gets zero: [`emit_ramp`] falls
/// back to a straight plunge before it looks at the fold.
pub(super) fn fold_walk_budget(max_angle_deg: f64) -> f64 {
    if max_angle_deg <= 0.0 || max_angle_deg >= 90.0 {
        return 0.0;
    }
    ENTRY_CLEARANCE / max_angle_deg.to_radians().tan() / 2.0
}

/// The shortest run of following cut that the fold gate of [`emit_ramp`]
/// admits: the tool radius (at least 1 mm) and, for a tool that does not
/// cut at its centre, its minimum ramp leg (G-SIMCORE).
pub(super) fn fold_min_run_mm(tool_radius_mm: f64, safety: &EntrySafety<'_>) -> f64 {
    ramp_min_run_mm(tool_radius_mm, safety.core)
}

/// The shortest run that a ramp laps: the tool radius (at least 1 mm) and,
/// for a tool that does not cut at its centre, its minimum ramp leg
/// (G-SIMCORE). The fold gate reads it ([`fold_min_run_mm`]), and the 3D
/// Rough planner reads it for the free run of a ramp entry (P39).
pub(crate) fn ramp_min_run_mm(
    tool_radius_mm: f64,
    core: Option<crate::tool::body::CoreZone>,
) -> f64 {
    tool_radius_mm
        .max(1.0)
        .max(core.map_or(0.0, |core| core.min_ramp_leg_mm()))
}

/// P39: the legs of the zigzag of [`emit_ramp`]: the direction of the out
/// leg and, when the caller planned the entry, the longest leg that it
/// permits. ONE value describes the shape: the 3D Rough planner chooses it
/// where the stock is in scope, reads the stock under it, stamps the moves
/// that [`emit_ramp`] writes for it, and the emitter ships the same moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RampLegs {
    /// The XY direction of the out leg.
    pub(crate) dir: (f64, f64),
    /// The longest leg (mm), or `None` for the cap of the angle alone
    /// ([`ramp_leg_cap_mm`]).
    pub(crate) max_leg_mm: Option<f64>,
}

impl RampLegs {
    /// Legs along `dir` with the cap of the angle alone.
    pub(crate) fn along(dir: (f64, f64)) -> Self {
        Self {
            dir,
            max_leg_mm: None,
        }
    }
}

/// The longest leg (mm) of the zigzag of [`emit_ramp`] at `max_angle_deg`:
/// one lap descends [`ENTRY_CLEARANCE`], and a tool that does not cut at
/// its centre keeps its minimum leg. `None` for an angle that [`emit_ramp`]
/// does not ramp at.
pub(crate) fn ramp_leg_cap_mm(
    max_angle_deg: f64,
    core: Option<crate::tool::body::CoreZone>,
) -> Option<f64> {
    let angle = core.map_or(max_angle_deg, |core| {
        core.clamp_ramp_angle_deg(max_angle_deg)
    });
    (angle > 0.0 && angle < 90.0).then(|| {
        leg_cap_mm(
            angle.to_radians().tan(),
            core.map_or(0.0, |core| core.min_ramp_leg_mm()),
        )
    })
}

/// The one formula of the leg cap ([`ramp_leg_cap_mm`], [`emit_ramp`]).
fn leg_cap_mm(tan: f64, min_leg: f64) -> f64 {
    (ENTRY_CLEARANCE / tan / 2.0).max(min_leg)
}

/// P29-8e (lead ruling Q8, F6): how far [`collect_following_cut`] walks for
/// a fold: the walk budget, and at least the run the gate asks for. With
/// the budget alone, a budget under the minimum run (a 20 degree rule angle
/// on a tool radius of 2.75 mm or more) refused every fine polyline, while
/// one arc move of the same cut passed: the same pass gave two answers.
pub(super) fn fold_walk_length(max_angle_deg: f64, min_run_mm: f64) -> f64 {
    fold_walk_budget(max_angle_deg).max(min_run_mm)
}

/// The XY extent (mm) that the fold run of an entry must have (row 16b): the
/// core diameter, for a tool that does not cut at its centre and an entry
/// that goes deeper into wood than its blades reach past the core. 0 for
/// each other entry, which keeps its moves.
///
/// The extent is the largest XY distance between two points of the run. A
/// run of any length with a smaller extent (a small circle, the first curl
/// of a spiral) keeps the core over the same cells, and no blade cuts them.
/// With this extent, each cell is at least one core radius from one of the
/// two points, so a blade goes over each cell.
pub(super) fn fold_min_extent_mm(safety: &EntrySafety<'_>, end: &P3) -> f64 {
    match (safety.core, plunge_refusal(safety, end)) {
        (Some(core), Some(_)) => core.diameter_mm(),
        (Some(_) | None, _) => 0.0,
    }
}

/// The XY extent of a run that grows point by point: it finds the path
/// length at which the extent reaches `want_mm`.
struct ExtentWalk {
    want_mm: f64,
    seen: Vec<(f64, f64)>,
    length_mm: f64,
    reached_at_mm: Option<f64>,
}

impl ExtentWalk {
    fn new(want_mm: f64, start: &P3) -> Self {
        Self {
            want_mm,
            seen: vec![(start.x, start.y)],
            length_mm: 0.0,
            reached_at_mm: (want_mm <= 0.0).then_some(0.0),
        }
    }

    /// Add the segment from the last point to `to`. The extent grows inside
    /// the segment, so the length is read at the first point of the segment
    /// that is `want_mm` from a point before it.
    fn push(&mut self, to: &P3) {
        if self.reached_at_mm.is_some() {
            return;
        }
        let Some(&(ax, ay)) = self.seen.last() else {
            return;
        };
        let (dx, dy) = (to.x - ax, to.y - ay);
        let seg = dx.hypot(dy);
        if seg <= 1e-12 {
            return;
        }
        let first = self
            .seen
            .iter()
            .filter_map(|&(px, py)| {
                // |a + s u - p| = want, for the unit direction u: the far
                // root, because the point `a` is inside the distance.
                let (rx, ry) = (ax - px, ay - py);
                let along = (rx * dx + ry * dy) / seg;
                let inside = self.want_mm * self.want_mm - (rx * rx + ry * ry);
                let s = (along * along + inside.max(0.0)).sqrt() - along;
                (s <= seg).then_some(s)
            })
            .min_by(f64::total_cmp);
        self.reached_at_mm = first.map(|s| self.length_mm + s);
        self.length_mm += seg;
        self.seen.push((to.x, to.y));
    }
}

/// Sample spacing (mm) used to linearise an arc in the following cut, and
/// to read the wood along an entry path.
pub(super) const FOLD_ARC_SPACING_MM: f64 = 0.5;

/// The Z rise (mm) over which a move of the following cut ends the fold
/// run: the tolerance of [`fold_ramp_points`] on the walked length, so a
/// level move with float noise in its Z does not end the run.
const FOLD_RISE_EPS_MM: f64 = 1e-6;

/// Collect the fed cut moves that follow the plunge at `from_idx`.
///
/// The walk starts AT the plunge target and stops at the first rapid, the
/// first following plunge, the first rise, or once it has `want` mm of XY
/// in hand — the most a fold can consume — and an XY extent of
/// `min_extent_mm` ([`fold_min_extent_mm`]). Arc moves are linearised.
///
/// The second value is the path length at which the run has that extent
/// (0 for an extent of 0), or `None` when the cut ends before.
///
/// Review 2026-11-15 F1: a rise is any move of the cut whose end is higher
/// than its start (a tab lift, a lead-out, a link). The run ends before
/// it, so a fold never runs over a tab: the walk drops a vertical lift (it
/// has no XY length), and a return chord to the low vertex then crossed
/// the tab below its top.
#[expect(
    clippy::indexing_slicing,
    reason = "bounded indexing in algorithmic code"
)]
pub(super) fn collect_following_cut(
    moves: &[Move],
    from_idx: usize,
    want: f64,
    min_extent_mm: f64,
) -> (Vec<P3>, Option<f64>) {
    let mut points = vec![moves[from_idx].target];
    let mut extent = ExtentWalk::new(min_extent_mm, &moves[from_idx].target);
    if want <= 0.0 {
        return (points, extent.reached_at_mm);
    }
    let mut acc = 0.0;
    let mut prev = moves[from_idx].target;
    for idx in from_idx + 1..moves.len() {
        let n = &moves[idx];
        let known = points.len();
        if !matches!(n.move_type, MoveType::Rapid) && n.target.z > prev.z + FOLD_RISE_EPS_MM {
            break;
        }
        match n.move_type {
            MoveType::Rapid => break,
            MoveType::Linear { .. } => {
                if is_plunge(&moves[idx - 1], n) {
                    break;
                }
                points.push(n.target);
            }
            MoveType::ArcCW { i, j, .. } => {
                points.extend(crate::geometry::arc_util::linearize_arc(
                    prev,
                    n.target,
                    i,
                    j,
                    true,
                    FOLD_ARC_SPACING_MM,
                ));
            }
            MoveType::ArcCCW { i, j, .. } => {
                points.extend(crate::geometry::arc_util::linearize_arc(
                    prev,
                    n.target,
                    i,
                    j,
                    false,
                    FOLD_ARC_SPACING_MM,
                ));
            }
        }
        let dx = n.target.x - prev.x;
        let dy = n.target.y - prev.y;
        acc += (dx * dx + dy * dy).sqrt();
        prev = n.target;
        for p in &points[known..] {
            extent.push(p);
        }
        if acc >= want && extent.reached_at_mm.is_some() {
            break;
        }
    }
    (points, extent.reached_at_mm)
}

/// Clearance height (mm) above cut depth to start ramping/helixing.
pub(crate) const ENTRY_CLEARANCE: f64 = 2.0;

/// The operation's own following cut moves, for a ramp to fold along
/// (G-RAMPCONTAIN, 2026-09-10).
///
/// [`emit_ramp`] used to draw two blind straight legs of
/// `ENTRY_CLEARANCE / tan(angle) / 2` mm — 19.08 mm at the shipped 3
/// degrees, for every depth per pass — from the entry column along the
/// first following chord. The emitter holds no region, no polygon and no
/// tool radius, so it could not constrain them: on
/// `fixtures/demo_pocket.svg` the return leg ran 11 mm past the pocket
/// wall and cut the surrounding stock, under a clean verdict
/// (UX-R03-001).
///
/// The fold rides [`Self::follow`] instead. Every point of that polyline
/// is a tool-centre point the generator itself placed at this level, so
/// the entry is contained wherever the operation's own cut is contained —
/// with no region polygon, no offset call and no tool radius needed at
/// emit time. The slope stays `tan(angle)` because Z is interpolated by
/// cumulative XY distance, and a chord is never longer than the arc it
/// replaces, so a folded leg is never steeper than the planned one.
///
/// `None` at the call site keeps the legacy straight legs. The adaptive3d
/// door passes `None`: it enters prism stock with `dir = (1.0, 0.0)` and a
/// leg past the mesh footprint cuts stock that operation is allowed to
/// cut (R0.2 §2.2).
pub(crate) struct RampFold<'a> {
    /// The fed cut moves that follow the plunge, in emission order,
    /// starting AT the plunge target. Arc moves are already linearised.
    /// The walk stops at the next rapid, the next plunge or the next rise
    /// (review 2026-11-15 F1: a tab lift ends the run).
    pub follow: &'a [P3],
    /// True where `follow` closes back onto the plunge target in XY, so
    /// the walk laps the ring rather than bouncing off its far end.
    pub closed: bool,
    /// Below this XY run length the fold degrades to a plunge. A run
    /// shorter than the tool radius is a scrub in place, not a ramp.
    pub min_run_mm: f64,
    /// The path length at which the run has the XY extent of
    /// [`fold_min_extent_mm`]: the walk out goes at least this far. `None`:
    /// the cut ends before, and the fold degrades to a plunge (row 16b).
    pub extent_at_mm: Option<f64>,
    /// The most laps the fold may lay over the run, or `None` for no cap.
    /// See [`RAMP_FOLD_MAX_LAPS`] and [`EntrySafety::fold_lap_cap`].
    pub lap_cap: Option<u32>,
}

/// Guard on the lap / bounce loop in [`extend_fold_path`]. A run of any
/// usable length reaches 19 mm in a handful of laps; the cap only stops a
/// degenerate run of near-zero-length segments from spinning.
const FOLD_EXTEND_MAX_ROUNDS: usize = 64;

/// The most laps a ramp fold may lay over its run (R10, 2026-09-18).
///
/// A lap is one traverse of the run. The count is the whole ramp's XY
/// length — out AND back, `2 * half_len` — divided by the run's XY length.
/// On a closed ring the run is the ring, so a lap is one circuit.
///
/// A fold exists to fit a ramp into a run of a few tool diameters. It does
/// not exist to saw a slot. The Corne waterline (§4.5 of the case
/// analysis) had a 2 mm run inside a 3 mm wall: a 2 mm drop at 3 degrees
/// is 38 mm of XY, so the fold laid 19 laps over that run at every level,
/// and the simulation showed the wall sawn to a row of pins. Above this
/// cap the fold returns empty and [`emit_ramp`] degrades to the plunge.
///
/// [`collect_following_cut`] stops at `half_len` mm of XY, so a run that
/// reaches the budget measures at most 2 laps here. The cap bites only on
/// a run SHORTER than half a ramp: 12.7 mm at the shipped 3 degrees.
///
/// Operator ruling 2026-09-18: the cap applies to the FINISHING roles only
/// (`UiProcessRole::Finish` and `SemiFinish`). A rough that laps a short
/// run is cutting material that has to go, and the alternative is a flat
/// end mill plunging into fresh stock, which is what G-RAMPTERRAIN restored
/// the ramps to avoid. `OperationType::ramp_fold_lap_cap` is the one
/// place that maps a role to this cap.
pub const RAMP_FOLD_MAX_LAPS: u32 = 3;

/// Grow `base` until its XY length reaches `want`, by lapping a closed
/// ring or bouncing off the far end of an open run.
///
/// Returns `base` unchanged when it is already long enough, and gives up
/// (returning what it has) on a run too degenerate to grow.
#[expect(
    clippy::indexing_slicing,
    reason = "every slice below is guarded by the `base.len() < 2` early return."
)]
fn extend_fold_path(base: &[P3], closed: bool, want: f64) -> Vec<P3> {
    let mut ext = base.to_vec();
    if base.len() < 2 {
        return ext;
    }
    let per_round = crate::geo::polyline_xy_length(base);
    if per_round <= 1e-9 {
        return ext;
    }
    let mut rounds = 0;
    while crate::geo::polyline_xy_length(&ext) < want && rounds < FOLD_EXTEND_MAX_ROUNDS {
        rounds += 1;
        if closed {
            // The ring returns to its own start, so replaying it from the
            // second point continues the lap without a duplicate vertex.
            ext.extend_from_slice(&base[1..]);
        } else {
            // Bounce: back down the run, then out along it again.
            let back: Vec<P3> = base.iter().rev().skip(1).copied().collect();
            ext.extend_from_slice(&back);
            ext.extend_from_slice(&base[1..]);
        }
    }
    ext
}

/// Walk `path` from its start for `want` mm of XY distance.
///
/// Returns every vertex crossed plus the interpolated turn-around point.
/// A path SHORTER than `want` is returned whole and therefore falls short.
/// That is not harmless — the same Z drop over less XY is a STEEPER ramp
/// than the angle dial asked for — so [`fold_ramp_points`] checks the
/// walked length and degrades to a plunge rather than emit it.
///
/// Review 2026-11-15 F1: a segment with no XY length adds no vertex, but
/// the vertex at that XY takes the higher Z of the two. The fold holds its
/// points at or above the walked Z, so a chord to that vertex stays at or
/// above the cut on both sides of it.
#[expect(
    clippy::indexing_slicing,
    reason = "`windows(2)` yields slices of exactly two elements."
)]
fn walk_fold_path(path: &[P3], want: f64) -> Vec<P3> {
    let mut walked = Vec::new();
    let Some(first) = path.first() else {
        return walked;
    };
    walked.push(*first);
    let mut acc = 0.0;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let seg = (dx * dx + dy * dy).sqrt();
        if seg <= 1e-12 {
            if let Some(last) = walked.last_mut() {
                last.z = last.z.max(b.z);
            }
            continue;
        }
        if acc + seg >= want {
            let t = (want - acc) / seg;
            walked.push(P3::new(a.x + dx * t, a.y + dy * t, a.z + (b.z - a.z) * t));
            return walked;
        }
        acc += seg;
        walked.push(b);
    }
    walked
}

/// Build the folded ramp: out along the cut polyline for `half_len`, then
/// back over the same ground to the entry column.
///
/// Z is interpolated by cumulative XY distance over the whole out-and-back,
/// from `ramp_start_z` at the entry column down to `end_z` when it returns
/// there. Each point is then FLOORED at the cut polyline's own Z, which is
/// inert on a level pass and stops the fold diving under a shallow carve.
///
/// The returned points exclude the starting position — the caller already
/// stands at `(entry column, ramp_start_z)`.
///
/// Returns empty when the ramp would lap the run more than
/// [`RAMP_FOLD_MAX_LAPS`] times (R10). The caller degrades to a plunge.
#[expect(
    clippy::indexing_slicing,
    reason = "`windows(2)` yields slices of exactly two elements."
)]
fn fold_ramp_points(
    follow: &[P3],
    closed: bool,
    half_len: f64,
    ramp_start_z: f64,
    end_z: f64,
    lap_cap: Option<u32>,
) -> Vec<P3> {
    // R10: the lap cap. `follow` starts AT the plunge target, and on a
    // closed ring it ends there too, so its XY length is the run length
    // in both cases: the open run, or one circuit of the ring. `None`
    // is a roughing role: no cap (operator ruling 2026-09-18).
    let run = crate::geo::polyline_xy_length(follow);
    if run <= 1e-9 {
        return Vec::new();
    }
    if let Some(cap) = lap_cap
        && 2.0 * half_len > f64::from(cap) * run
    {
        return Vec::new();
    }
    let extended = extend_fold_path(follow, closed, half_len);
    let out = walk_fold_path(&extended, half_len);
    if out.len() < 2 {
        return Vec::new();
    }
    // The walk must reach the full half length. Falling short would drop the
    // same 2 mm over less XY, which is a ramp STEEPER than the angle dial
    // asked for. The caller degrades to a plunge instead.
    //
    // `extend_fold_path` cannot cap out on a run the caller admits — its
    // guard is 64 rounds and the caller refuses a run under 1 mm, so the
    // extension reaches at least 64 mm against a half length of 19.08 mm at
    // the shipped 3 degrees. The lap cap above refuses earlier still: a run
    // that passes it is at least `2 * half_len / RAMP_FOLD_MAX_LAPS` long.
    // This check stays as a second guard behind both.
    if crate::geo::polyline_xy_length(&out) < half_len - 1e-6 {
        return Vec::new();
    }
    // Out, then the same vertices in reverse: the classic zigzag ramp bent
    // onto the cut path.
    let mut path: Vec<P3> = out.clone();
    path.extend(out.iter().rev().skip(1).copied());

    let total = crate::geo::polyline_xy_length(&path);
    if total <= 1e-9 {
        return Vec::new();
    }
    let drop = ramp_start_z - end_z;
    let mut acc = 0.0;
    let mut points = Vec::with_capacity(path.len());
    for (idx, w) in path.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        acc += (dx * dx + dy * dy).sqrt();
        let planned_z = ramp_start_z - drop * (acc / total);
        // The last point must land exactly on the entry target, so the
        // cut that follows starts where the generator put it.
        let is_last = idx + 2 == path.len();
        let z = if is_last { end_z } else { planned_z.max(b.z) };
        points.push(P3::new(b.x, b.y, z));
    }
    points
}

/// How far `points` (from `start`) break the dwell rule of `core` in wood
/// that stands to `top_z`: the largest rise (mm) that
/// [`CoreZone::clamp_descents`](crate::tool::body::CoreZone::clamp_descents)
/// asks for. That rule reads each vertex, so the straight pieces are split
/// at [`FOLD_ARC_SPACING_MM`]. The descent above `top_z` is in air.
pub(super) fn dwell_excess_mm(core: &CoreZone, start: P3, points: &[P3], top_z: f64) -> f64 {
    let in_wood = |p: P3| P3::new(p.x, p.y, p.z.min(top_z));
    let mut path = vec![in_wood(start)];
    let mut from = start;
    for &to in points {
        let xy = (to.x - from.x).hypot(to.y - from.y);
        let pieces = crate::util::steps::steps(xy, FOLD_ARC_SPACING_MM)
            .unwrap_or(1)
            .max(1);
        for k in 1..=pieces {
            path.push(in_wood(from + (to - from) * (k as f64 / pieces as f64)));
        }
        from = to;
    }
    let mut held = path.clone();
    core.clamp_descents(&mut held, &crate::tool::body::FedLead::default());
    held.iter()
        .zip(&path)
        .map(|(h, p)| h.z - p.z)
        .fold(0.0, f64::max)
}

/// Row 16c: the shortest fold from `fold_at(half_len)` on that holds the
/// dwell rule of the core, with its excess ([`dwell_excess_mm`]). A
/// turn-around close to an end or a corner of the line leaves a leg shorter
/// than the core, and the core then goes down over wood that no blade cut.
/// One core diameter more walk moves the turn-around a full leg away. Where
/// no length in that range holds the rule, the fold with the least excess
/// comes back.
pub(super) fn fold_with_least_excess(
    core: &CoreZone,
    start: P3,
    top_z: f64,
    half_len: f64,
    fold_at: impl Fn(f64) -> Vec<P3>,
) -> (Vec<P3>, f64) {
    let steps = crate::util::steps::steps(core.min_ramp_leg_mm(), FOLD_ARC_SPACING_MM).unwrap_or(0);
    let mut best = fold_at(half_len);
    let mut least = dwell_excess_mm(core, start, &best, top_z);
    for k in 1..=steps {
        if best.is_empty() || least <= NON_CENTRE_CUTTING_TOL_MM {
            break;
        }
        let longer = fold_at(half_len + k as f64 * FOLD_ARC_SPACING_MM);
        let excess = dwell_excess_mm(core, start, &longer, top_z);
        if !longer.is_empty() && excess < least {
            best = longer;
            least = excess;
        }
    }
    (best, least)
}

/// Row 16h: the fold over `run` that holds the dwell rule of the core.
///
/// The search of [`fold_with_least_excess`] changes only the last
/// turn-around. A corner near the end of the run is in each lap, so no
/// length holds the rule there. The function then drops the last piece of
/// the run, then the last two, and so on, and takes the first fold with no
/// excess. A shorter run is a part of the same cut, so the fold stays on the
/// cut. It is at least `least_run_mm` long: the least run length of the fold
/// gate, and the extent of row 16b.
///
/// Where no part holds the rule (a ring little wider than the core), the
/// fold of the whole run stays, and the core check of the simulation judges
/// it.
fn fold_that_holds_the_dwell(
    core: &CoreZone,
    start: P3,
    top_z: f64,
    half_len: f64,
    (run, closed): (&[P3], bool),
    least_run_mm: f64,
    fold_at: impl Fn(&[P3], bool, f64) -> Vec<P3>,
) -> Vec<P3> {
    let (whole, excess) = fold_with_least_excess(core, start, top_z, half_len, |half| {
        fold_at(run, closed, half)
    });
    if whole.is_empty() || excess <= NON_CENTRE_CUTTING_TOL_MM {
        return whole;
    }
    let mut part = run;
    while let Some((_, shorter)) = part.split_last() {
        part = shorter;
        if part.len() < 2 || crate::geo::polyline_xy_length(part) < least_run_mm {
            break;
        }
        // A part of a ring does not come back to its start.
        let (fold, excess) = fold_with_least_excess(core, start, top_z, half_len, |half| {
            fold_at(part, false, half)
        });
        if !fold.is_empty() && excess <= NON_CENTRE_CUTTING_TOL_MM {
            return fold;
        }
    }
    whole
}

/// How far above a measured material top the rapid stops, and the default
/// `entry_clearance_mm` (operator ruling 2026-09-25: never helix or ramp
/// air). The same 0.5 mm the adaptive3d planner's rapid floor keeps over
/// its conservative stock read.
pub const ENTRY_CONTACT_CLEARANCE: f64 = 0.5;

/// Row 22 (cut safety 2026-12-26): is the stock read `read` a measure of the
/// stock top? `fresh_top` is the nominal top of a stock that the op built
/// itself; `None` for a stock of before the op.
///
/// A read of a fresh prism is a number of the job, not a measure, until this
/// op cut the wood lower there. The grid holds its tops as `f32`, so the
/// compare with the nominal top in `f32` is exact and needs no slack.
///
/// One rule for the two doors that read an own stock: `apply_entry` and the
/// adaptive3d planner (`clearing.rs::plan_entry`).
#[expect(
    clippy::cast_possible_truncation,
    reason = "the grid holds its tops as f32, so the nominal top takes the same rounding"
)]
pub(crate) fn top_is_measured(read: f64, fresh_top: Option<f64>) -> bool {
    fresh_top.is_none_or(|nominal| read < f64::from(nominal as f32))
}

/// The shared first half of a helix or ramp entry (operator rulings
/// 2026-09-24 and 2026-09-25): go down through AIR with straight moves only,
/// and return the Z the helix or ramp starts at.
///
/// - `safety.stock_top` (`material_top`) is the highest the material can
///   stand under the entry. `stock_top_measured` says that it is a measure
///   ([`top_is_measured`]), not the nominal stock top.
/// - A rapid goes down to `material_top + ENTRY_CONTACT_CLEARANCE` on a
///   measured top. On a nominal top the rapid stops at `+ ENTRY_CLEARANCE`
///   (real stock can be thicker than nominal). A straight feed then goes
///   down to `material_top + contact_clearance` (the operation's
///   `entry_clearance_mm`), where the helix or ramp starts and takes
///   everything below. On a top that the caller read, measured or nominal
///   (row 22), a larger clearance does not lift the start: it is never higher
///   than `ENTRY_CONTACT_CLEARANCE` above the highest top. `contact_top`
///   (`core_contact_top` for a tool with a core), when the caller has a
///   closer read than the conservative `material_top`, sets the start
///   instead.
/// - At or below the target there is no material: the same straight moves
///   go down to the target. Then it returns `None`: the entry is done.
/// - G-BOARDRAPID: a target in unknown space below the stock bottom keeps
///   the rapid above the bottom (`safety.rapid_limit_z`).
fn rapid_to_entry_top(
    tp: &mut Toolpath,
    start: &P3,
    end: &P3,
    safety: &EntrySafety<'_>,
    feed_rate: f64,
) -> Option<f64> {
    use crate::toolpath::MoveIntent;
    let material_top = safety.stock_top;
    let measured = safety.stock_top_measured;
    let contact_clearance = safety.contact_clearance;
    // G-CENTRECUT: the cell-centre read alone can call a column open where
    // wood stands under the core. A tool with a core trusts only the read
    // that keeps such a sliver visible (row 16e), else the conservative
    // `material_top`. Wood that stands higher farther along the run does not
    // lift the start: the ramp goes through it, and no straight feed does.
    let contact_top = if safety.core.is_some() {
        safety.core_contact_top.map(|top| top.min(material_top))
    } else {
        safety.contact_top
    };
    let air = contact_top.unwrap_or(material_top) <= end.z + 1e-6;
    // G-BOARDRAPID: `rapid_limit_z` moves only the rapid. The feed takes the
    // air between it and the contact start.
    let top = material_top.max(end.z).max(safety.rapid_limit_z);
    let contact = if air {
        end.z
    } else {
        let start = contact_top.unwrap_or(material_top).max(end.z) + contact_clearance.max(0.0);
        // Row 22: a read of the nominal top (`contact_top` states a read).
        // Its rapid stops higher than on a measured top; the start does not
        // go up with it.
        if measured || safety.contact_top.is_none() {
            start
        } else {
            start.min(top + ENTRY_CONTACT_CLEARANCE)
        }
    };
    let rapid_floor = if measured {
        top + ENTRY_CONTACT_CLEARANCE
    } else {
        top + ENTRY_CLEARANCE
    };
    let mut z = start.z;
    if z - rapid_floor > 0.1 {
        tp.rapid_to_with_intent(P3::new(start.x, start.y, rapid_floor), MoveIntent::Linking);
        z = rapid_floor;
    }
    if z - contact > 1e-6 {
        let target = if air {
            *end
        } else {
            P3::new(start.x, start.y, contact)
        };
        // K4: the air lead above the entry (`EntryApproach`); with `air`
        // it goes to the target through air only.
        tp.feed_to_with_intent(target, feed_rate, MoveIntent::EntryApproach);
        z = contact;
    }
    if air { None } else { Some(z) }
}

/// Row 55 (cut safety 2026-12-26): how fast the moves of one ramp or helix
/// entry go down.
///
/// The op makes its ramp feed for ONE slope, the slope that the op states
/// (`feeds::EntryRampFeed`). Some shipped moves are steeper: a sample that the
/// model lifted, and then the return to the planned line; a chord that the
/// chord lift raised; a rest ladder that laps at its own slope; a bore that
/// keeps the stated pitch on a smaller radius. At the ramp feed such a move
/// goes down faster than the tool may plunge.
///
/// Rows 59 and 58: the helix of a Bore ([`Self::of_bore`]) and the lifted
/// points of a lead ([`Self::of_lead`]) hold their Z rate through this law too.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EntryDescentLaw {
    ramp_feed: f64,
    /// The highest Z rate (mm/min) of a move of the entry.
    z_rate_limit: f64,
    cap: DescentCap,
}

/// The moves that get a `feed_cap` from [`EntryDescentLaw`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DescentCap {
    /// A move that the law slows down. No later stage lifts the others: the
    /// entry feed rule holds an entry move at the ramp feed. The modulation
    /// keeps the feed of a lead, and the feed optimiser refuses a 3D op, the
    /// only op whose leads leave the cut plane.
    SlowedMoves,
    /// Each move that goes down. The helix of a Bore is a cut (L-15), so the
    /// entry feed rule does not read it and the modulation can lift it.
    EachDescent,
}

impl EntryDescentLaw {
    /// `planned` is the ramp or the helix that the emitter lays, after the
    /// clamps of the tool. The limit is the Z rate, at the ramp feed, of a move
    /// at the planned or the stated slope, the smaller one. It is never less
    /// than `plunge_rate`, and it is `plunge_rate` where one of the two has no
    /// valid slope. With no ramp feed the entry goes at `plunge_rate`.
    fn new(ramp_feed: Option<EntryRampFeed>, plunge_rate: f64, planned: EntryGeometry) -> Self {
        let Some(ramp) = ramp_feed else {
            return Self {
                ramp_feed: plunge_rate,
                z_rate_limit: plunge_rate,
                cap: DescentCap::SlowedMoves,
            };
        };
        let slope = match (shipped_slope(planned), shipped_slope(ramp.stated())) {
            (Some(planned), Some(stated)) => planned.min(stated),
            (None, _) | (_, None) => 0.0,
        };
        let sin = slope / slope.hypot(1.0);
        Self {
            ramp_feed: ramp.mm_min(),
            z_rate_limit: plunge_rate.max(ramp.mm_min() * sin),
            cap: DescentCap::SlowedMoves,
        }
    }

    /// Row 59: the law of the helix down of a Bore. `planned` is the helix
    /// that ships: the radius of the tool centre, and the depth of one of the
    /// whole turns. [`HELIX_STEPS_PER_REV`] is its step count too.
    pub(crate) fn of_bore(
        ramp_feed: Option<EntryRampFeed>,
        plunge_rate: f64,
        planned: EntryGeometry,
    ) -> Self {
        Self {
            cap: DescentCap::EachDescent,
            ..Self::new(ramp_feed, plunge_rate, planned)
        }
    }

    /// Row 58: the law of a lead that goes at `lead_feed`. A lead has no
    /// planned and no stated slope, so its limit is the plunge rate.
    pub(super) fn of_lead(lead_feed: f64, plunge_rate: f64) -> Self {
        Self {
            ramp_feed: lead_feed,
            z_rate_limit: plunge_rate,
            cap: DescentCap::SlowedMoves,
        }
    }

    /// Feed `points` from `seed`, where the tool stands. A move goes at the
    /// ramp feed while its Z rate holds the limit; a steeper move goes at the
    /// feed that holds it. That feed is also the `feed_cap` of the move,
    /// because the feed optimiser and the modulation can raise a feed later.
    /// The path does not change.
    ///
    /// The slack takes only float rounding, so a move at the planned slope
    /// keeps the ramp feed. An emitter makes a coordinate in 8 roundings or
    /// fewer from numbers no larger than the farthest coordinate. The Z of a
    /// helix or of a fold comes from a running sum, with one more rounding for
    /// each point, of numbers no larger than that coordinate or the path length.
    ///
    /// A held move that has the slope of the held move before it, to that
    /// slack, takes the same feed bit for bit. The arc fit joins only equal
    /// caps, so without this a held helix ships as short chords. The same is
    /// true for the caps of [`DescentCap::EachDescent`].
    pub(crate) fn feed(
        self,
        tp: &mut Toolpath,
        seed: P3,
        points: &[P3],
        intent: crate::toolpath::MoveIntent,
    ) {
        let mut reach = seed.x.abs().max(seed.y.abs()).max(seed.z.abs());
        let mut from = seed;
        let mut length = 0.0;
        for &p in points {
            reach = reach.max(p.x.abs()).max(p.y.abs()).max(p.z.abs());
            length += (p - from).norm();
            from = p;
        }
        let slack = f64::EPSILON * (8 + points.len()) as f64 * (reach + length);
        from = seed;
        let mut last_limit: Option<f64> = None;
        for &p in points {
            let down = from.z - p.z;
            let at_limit = self.z_rate_limit * (p - from).norm();
            let steep = self.ramp_feed * (down - slack) > at_limit;
            let same_slope =
                |f: &f64| f * (down - slack) <= at_limit && at_limit <= f * (down + slack);
            let limit = descent_feed(from, p, self.z_rate_limit)
                .filter(|_| steep || self.cap == DescentCap::EachDescent)
                .map(|feed| last_limit.filter(same_slope).unwrap_or(feed));
            last_limit = limit;
            let feed = limit.filter(|_| steep).unwrap_or(self.ramp_feed);
            tp.feed_to_with_intent(p, feed, intent);
            if let Some(m) = tp.moves.last_mut() {
                // The slack can put the limit a rounding under the ramp feed.
                m.feed_cap = limit.map(|cap| cap.max(feed));
            }
            from = p;
        }
    }
}

/// The slope (drop per mm of XY travel) of the moves that ship for `entry`:
/// tan θ of its one owner, `EntryGeometry::tan_theta`. A helix ships as chords
/// of [`HELIX_STEPS_PER_REV`] steps, and a chord is shorter than its arc, so
/// its slope is higher by arc / chord. The planned and the stated entry both
/// go through this function, so equal entries have equal slopes.
fn shipped_slope(entry: EntryGeometry) -> Option<f64> {
    let half_step = std::f64::consts::PI / HELIX_STEPS_PER_REV as f64;
    let arc_over_chord = match entry {
        EntryGeometry::Ramp { .. } => 1.0,
        EntryGeometry::Helix { .. } => half_step / half_step.sin(),
    };
    entry.tan_theta().map(|tan| tan * arc_over_chord)
}

/// A straight plunge from `start` to `end` (the same XY) that goes down
/// through air by rapid ([`rapid_to_entry_top`], the shared first half of
/// a helix or ramp entry), then feeds the rest straight down at
/// `feed_rate` (G-ADAPTPASSLOAD round 4).
///
/// G-CENTRECUT: returns the refusal when the tool does not cut at its
/// centre and the plunge goes deeper into stock than the protrusion.
#[must_use]
pub(crate) fn emit_stock_aware_plunge(
    tp: &mut Toolpath,
    start: &P3,
    end: &P3,
    feed_rate: f64,
    safety: &EntrySafety<'_>,
) -> Option<NonCentreCuttingRefusal> {
    use crate::toolpath::MoveIntent;
    // `None`: the whole descent is air, no plunge into stock.
    rapid_to_entry_top(tp, start, end, safety, feed_rate)?;
    tp.feed_to_with_intent(*end, feed_rate, MoveIntent::EntryPlunge);
    plunge_refusal(safety, end)
}

/// G-CENTRECUT: the warning of a straight plunge to `end` under the tool's
/// core zone (`CoreZone::plunge_refusal`), or `None` for a centre-cutting
/// tool.
///
/// P22-0c-3 (lead ruling on item 2, wanaka idx 14 move 21244): the depth
/// is measured from the material top under the CORE disc
/// (`EntrySafety::core_top`, the kernel's read), else from the material
/// top the caller gives (`stock_top`); never from the entry start, whose
/// clearance is air. The blade ring cuts the wood outside the core.
pub(super) fn plunge_refusal(
    safety: &EntrySafety<'_>,
    end: &P3,
) -> Option<NonCentreCuttingRefusal> {
    let top = safety.core_top.unwrap_or(safety.stock_top);
    safety.core.and_then(|core| core.plunge_refusal(top, *end))
}

#[expect(
    clippy::too_many_arguments,
    reason = "eight parameters, one over clippy's threshold. The eighth is `fold`, and grouping the rest into a struct would move the emitter's existing contract for one added argument."
)]
#[must_use]
pub(crate) fn emit_ramp(
    tp: &mut Toolpath,
    start: &P3,
    end: &P3,
    legs_of: RampLegs,
    max_angle_deg: f64,
    feed_rate: f64,
    safety: &EntrySafety<'_>,
    fold: Option<&RampFold<'_>>,
) -> Option<NonCentreCuttingRefusal> {
    use crate::toolpath::MoveIntent;
    let dir = legs_of.dir;
    // G-CENTRECUT / G-SIMCORE (P22-0b): the zigzag angle of the tool caps
    // the ramp (`max_ramp_slope`: the reversal dwell, not the straight-line
    // limit).
    let max_angle_deg = safety.core.map_or(max_angle_deg, |core| {
        core.clamp_ramp_angle_deg(max_angle_deg)
    });
    // The operation's ramp feed rides the ramp moves through material; a
    // straight feed through air and the plunge fallback keep `feed_rate`.
    if max_angle_deg <= 0.0 || max_angle_deg >= 90.0 {
        // Invalid angle — fall back to straight plunge (never under
        // G-CENTRECUT: the clamp above gives a valid angle).
        tp.feed_to_with_intent(*end, feed_rate, MoveIntent::EntryPlunge);
        return None;
    }
    let tan = max_angle_deg.to_radians().tan();
    let planned = EntryGeometry::Ramp {
        angle_deg: max_angle_deg,
    };
    let law = EntryDescentLaw::new(safety.ramp_feed, feed_rate, planned);

    // G-ISOCLIPENTRY: on a REST-DRIVEN pass the two-leg zigzag below is not
    // bite budgeted. Its closing leg returns to the start column and takes the
    // whole remaining depth off it in one pass, and the vertical pre-plunge
    // above it takes whatever stands between the clearance height and
    // `end.z + ENTRY_CLEARANCE`. Against the MODEL that depth is nothing —
    // the ramp starts 2 mm over the finished surface. Against the stock an
    // upstream tool left standing it is the rest depth, measured on the
    // wanaka200 tier-1 islands as a 1.67 mm bite at the entry column.
    //
    // Where a rest stock is in scope, plan the bite-budgeted lap ladder
    // instead — `pencil::plan_entry_ramp`, the same construction site and the
    // same physical model the pencil family uses against G-ENTRYLOAD. The run
    // is SYNTHESISED from `dir`, because this emitter holds a direction rather
    // than the polyline it is entering: two points one window apart, the far
    // one lifted to the probe floor so no lap chord can sag under the surface.
    // G-SIMCORE (P22-0b): a tool that does not cut at its centre needs legs
    // of at least the core diameter (`min_ramp_leg_mm`), on the rest ladder
    // and on the zigzag below.
    let min_leg = safety.core.map_or(0.0, |core| core.min_ramp_leg_mm());
    if let Some(probe) = &safety.surface
        && let Some(stock) = probe.rest_stock
    {
        let contact = crate::finish::pencil::tip_contact_radius(probe.cutter);
        // P22-0c-2: a tool that does not cut at its centre needs a window of
        // at least the core diameter (`CoreZone::min_ramp_leg_mm`); the
        // ladder then laps it at the core zigzag slope.
        let window = crate::finish::pencil::entry_ramp_window_mm(contact).max(min_leg);
        let far_xy = (end.x + dir.0 * window, end.y + dir.1 * window);
        // G-ISOCLIPRAMPFALL: where a rest stock is in scope this emitter is
        // LADDER OR PLUNGE, and never the legacy legs below. Both of the
        // planner's abstentions used to fall through to them, and the legs
        // are `ENTRY_CLEARANCE / tan(angle)` mm long — 38 mm at the shipped
        // 3 degrees — clipped only to the MODEL floor. On a rest-driven pass
        // that floor lies BELOW the material, so the return leg walks back
        // across standing rest stock at full depth. Measured on the
        // wanaka200 tier-1 islands at 0.2 mm: 1.394 mm off one column, 2.8x
        // the per-lap budget, on a move the post-clip door then declined to
        // re-plan because it already carried an `EntryRamp` tag.
        //
        // The far point's floor stops the lap chords sagging under the
        // model. When the probe has no answer there — the window leaves the
        // mesh footprint — the entry depth itself is the conservative floor:
        // the ladder never descends below `max(level, run z)`, so a flat far
        // point can only make the laps shallower.
        let far_floor = probe.floor_z(far_xy.0, far_xy.1).unwrap_or(end.z);
        let run = [*end, P3::new(far_xy.0, far_xy.1, far_floor.max(end.z))];
        match crate::finish::pencil::plan_entry_ramp(
            &run,
            stock,
            contact,
            start.z,
            true,
            safety.core,
        ) {
            Some(plan) => {
                // Air only: the ladder starts at the conservative stock
                // ceiling read over the whole window.
                if plan.air_descent_z < start.z - 1e-9 {
                    tp.feed_to_with_intent(
                        P3::new(start.x, start.y, plan.air_descent_z),
                        feed_rate,
                        MoveIntent::EntryApproach,
                    );
                }
                // P40: the laps run between the entry and the far point of
                // the window; a wall of the model can stand between them.
                let seed = tp.moves.last().map_or(*start, |m| m.target);
                let held = hold_entry_chords(seed, plan.points, safety);
                law.feed(tp, seed, &held, MoveIntent::EntryRamp);
            }
            None => {
                // Nothing stands over the window that the budget does not
                // already cover, so descend at the entry column. The
                // generator put that target on the intended surface, which
                // is what `OffMeshEntry::PlungeFallback` states as the
                // policy for an entry the shaped manoeuvre cannot serve.
                // The rapid keeps the air part at rapid speed, as the legacy
                // pre-descent did.
                // The conservative ceiling can read BELOW the target where the
                // upstream tool already cut this column past it, so the rapid
                // floor is held one plunge clearance over the target: a rapid
                // to the target itself leaves a zero-length feed, and no rapid
                // at all feeds the whole descent from safe Z through air.
                // G-BOARDRAPID: nor does the rapid go below the stock bottom.
                let limit = stock.rapid_limit_z(end.x, end.y, contact, end.z);
                let air_z = stock
                    .max_conservative_top_z_in_disc(end.x, end.y, contact)
                    .map_or(start.z, |top| {
                        top.max(limit) + crate::toolpath::PLUNGE_CLEARANCE_MM
                    })
                    .max(end.z + crate::toolpath::PLUNGE_CLEARANCE_MM);
                if air_z < start.z - 1e-9 {
                    tp.rapid_to_with_intent(P3::new(start.x, start.y, air_z), MoveIntent::Linking);
                }
                tp.feed_to_with_intent(*end, feed_rate, MoveIntent::EntryPlunge);
                // P22-0c-3: the rest stock is the stock this plunge meets;
                // the depth reads it under the core disc (the kernel's read).
                let core_top = safety
                    .core
                    .and_then(|core| {
                        crate::stock::contact::core_material_top(stock, &core, end.x, end.y)
                    })
                    .or(safety.core_top);
                return plunge_refusal(
                    &EntrySafety {
                        core_top,
                        ..*safety
                    },
                    end,
                );
            }
        }
        return None;
    }

    // Full-depth rule (operator ruling 2026-09-24): the ramp takes ALL the
    // material. The tool rapids to the clearance above the material top
    // (`stock_top`, the best top the caller has) and ramps from there at
    // `max_angle_deg` down to the target. A straight feed goes only through
    // air. (Before the ruling the ramp took the last `ENTRY_CLEARANCE` only
    // and fed a straight plunge through the material above it.)
    let ramp_start_z = rapid_to_entry_top(tp, start, end, safety, feed_rate)?;

    let ramp_dz = (ramp_start_z - end.z).max(0.1);
    let ramp_xy_len = ramp_dz / tan;

    // The zigzag goes out along `dir` and back, so each leg descends at the
    // angle. A leg is no longer than the one leg of the old 2 mm ramp; a
    // deeper ramp laps the same ground more times.
    // G-SIMCORE (P22-0b): a tool that does not cut at its centre needs legs
    // of at least the core diameter (`min_ramp_leg_mm`); a shallow ramp then
    // descends less steeply than the angle.
    let half_len = ramp_xy_len / 2.0;
    // P39: a planned entry permits a shorter leg; the ramp then laps more.
    let leg_cap = leg_cap_mm(tan, min_leg);
    let leg_cap = legs_of
        .max_leg_mm
        .map_or(leg_cap, |max| max.min(leg_cap).max(min_leg));
    let legs = crate::util::steps::steps(ramp_xy_len, 2.0 * leg_cap)
        .unwrap_or(0)
        .saturating_mul(2)
        .max(2);
    let leg = (ramp_xy_len / legs as f64).max(min_leg);
    let mut planned = Vec::with_capacity(legs + 1);
    planned.push(P3::new(start.x, start.y, ramp_start_z));
    for k in 1..=legs {
        let out = k % 2 == 1;
        let z = ramp_start_z - ramp_dz * (k as f64 / legs as f64);
        let (x, y) = if out {
            (start.x + dir.0 * leg, start.y + dir.1 * leg)
        } else {
            (start.x, start.y)
        };
        planned.push(if k == legs {
            P3::new(start.x, start.y, end.z)
        } else {
            P3::new(x, y, z)
        });
    }

    if let Some(probe) = &safety.surface {
        // G-RAMPTERRAIN: clip the legs to the drop-cutter floor. On a
        // lost surface contact, fall back to the straight plunge — the
        // plunge target sits on the intended surface by construction.
        // K5 CentreCut (P7 C): a clipped leg that rides over higher
        // terrain drops steeply at its end. A tool that does not cut at its
        // centre re-plans the descent over the clip floor at its limit
        // slope instead (`replan_descent_at_limit`).
        let clipped = match safety.core {
            Some(_) => replan_descent_at_limit(
                start,
                ramp_start_z,
                end,
                dir,
                leg,
                legs,
                // G-SIMCORE (P22-0b): the clamped ramp angle, not the
                // straight-line limit.
                tan,
                probe,
            ),
            // P39: planned legs ship the whole clipped profile.
            None => clip_polyline_to_floor(&planned, probe, legs_of.max_leg_mm.is_some()),
        };
        match clipped {
            Some(points) => {
                // P40: the clip reads the floor at samples; the chords
                // between them hold the model through the ONE chord lift.
                let seed = P3::new(start.x, start.y, ramp_start_z);
                let held = hold_entry_chords(seed, points, safety);
                law.feed(tp, seed, &held, MoveIntent::EntryRamp);
            }
            None => {
                tp.feed_to_with_intent(*end, feed_rate, MoveIntent::EntryPlunge);
                return plunge_refusal(safety, end);
            }
        }
    } else if let Some(fold) = fold {
        // G-RAMPCONTAIN: no surface probe, so this is a PRISM operation and
        // the legs below it were blind in XY as well as in Z. Fold them
        // along the operation's own following cut instead — see
        // [`RampFold`]. The degrade is a plunge, never a refusal: the entry
        // column is a cut point of the operation by construction.
        //
        // R10 (2026-09-18): containment alone is not enough. A fold that
        // stays on the cut but laps a 2 mm run 19 times is contained AND a
        // saw. `fold_ramp_points` also returns empty above
        // [`RAMP_FOLD_MAX_LAPS`], and that empty takes the same plunge.
        let run = crate::geo::polyline_xy_length(fold.follow);
        // G-SIMCORE (P22-0b): a fold laps its run like a zigzag leg, so a
        // non-centre-cutting tool needs a run of at least `min_ramp_leg_mm`.
        // Row 16b: it also needs the extent of the core diameter, and the
        // walk out must reach it. The slope then only decreases.
        let folded = match fold.extent_at_mm {
            Some(extent_at) if fold.follow.len() >= 2 && run >= fold.min_run_mm.max(min_leg) => {
                let fold_at = |run: &[P3], closed: bool, half_len: f64| {
                    fold_ramp_points(run, closed, half_len, ramp_start_z, end.z, fold.lap_cap)
                };
                let half_len = half_len.max(extent_at);
                match safety.core {
                    Some(core) => fold_that_holds_the_dwell(
                        &core,
                        P3::new(start.x, start.y, ramp_start_z),
                        // The highest wood along the run, not only at the
                        // entry column.
                        safety
                            .core_contact_top
                            .or(safety.core_top)
                            .unwrap_or(safety.stock_top),
                        half_len,
                        (fold.follow, fold.closed),
                        fold.min_run_mm.max(min_leg).max(extent_at),
                        fold_at,
                    ),
                    None => fold_at(fold.follow, fold.closed, half_len),
                }
            }
            Some(_) | None => Vec::new(),
        };
        if folded.is_empty() {
            tp.feed_to_with_intent(*end, feed_rate, MoveIntent::EntryPlunge);
            return plunge_refusal(safety, end);
        } else {
            let seed = P3::new(start.x, start.y, ramp_start_z);
            law.feed(tp, seed, &folded, MoveIntent::EntryRamp);
        }
    } else {
        // Legacy blind legs — honest only with no mesh surface to probe AND
        // no following cut to fold along. The adaptive3d door is the one
        // caller that lands here (R0.2 section 2.2).
        if let Some((seed, legs)) = planned.split_first() {
            law.feed(tp, *seed, legs, MoveIntent::EntryRamp);
        }
    }
    None
}

/// P40: the ONE owner of the lifted profile of an entry. `points` are the
/// points an emitter is about to ship over a surface probe (clipped legs,
/// helix turns), and `seed` is where the tool stands before the first of
/// them. Each chord passes the chord lift of the cuts and links of a 3D
/// Rough (`surface::chord_lift::lift_chords_to_leave`, G-DRAPEGAP) with
/// the cutter of the probe and [`EntrySafety::chord_lift`], so its interior
/// holds the model plus the stock to leave.
///
/// The clips read the floor at samples (`ENTRY_CLIP_SPACING_MM`, or 10
/// degrees of a helix turn). Two samples on the two sides of a wall of the
/// model gave a chord through the top edge of the wall (Wanaka back id 2:
/// 33 replay nodes, to 1.72 mm; the model gouge guard samples a move at a
/// quarter of the diameter and did not see a chord 0.5 mm long).
///
/// The lift only raises a point and inserts points. With no chord under
/// the rest height the points come back as they are (the same bytes). A
/// tool with a centre core passes its descent rule again after a lift
/// (`CoreZone::clamp_descents`: a raised point can make the next piece
/// steeper than its limit), the order of the cut pipeline.
fn hold_entry_chords(seed: P3, points: Vec<P3>, safety: &EntrySafety<'_>) -> Vec<P3> {
    let (Some(probe), Some(lift)) = (&safety.surface, &safety.chord_lift) else {
        return points;
    };
    hold_chords_over_probe(seed, points, probe, *lift, safety.core)
}

/// The kernel of [`hold_entry_chords`]: the chord lift over `probe`, then
/// the descent rule of `core`. The lead door
/// ([`super::apply_lead_in_out`], P48) holds no [`EntrySafety`], so it
/// calls this with its probe and [`ChordLift::SURFACE_OP`].
pub(super) fn hold_chords_over_probe(
    seed: P3,
    points: Vec<P3>,
    probe: &EntrySurfaceProbe<'_>,
    lift: ChordLift,
    core: Option<crate::tool::body::CoreZone>,
) -> Vec<P3> {
    let mut path = Vec::with_capacity(points.len() + 1);
    path.push(seed);
    path.extend_from_slice(&points);
    let mut held = crate::surface::chord_lift::lift_chords_to_leave(
        &path,
        probe.mesh,
        probe.index,
        probe.cutter,
        probe.stock_to_leave,
        lift.tolerance_mm,
    );
    if held == path {
        return points;
    }
    if let Some(core) = core {
        core.clamp_descents(&mut held, &crate::tool::body::FedLead::default());
    }
    // The seed is the tool position: no move goes to it. G-LEADRIM: a raised
    // seed ships. The model stands over the entry column for the cutter of
    // the probe (the wall of a pocket), and the path holds only from the
    // raised height: from the tool position the first chord went through the
    // rim (0.23 mm, Steep and Shallow, ramp entry).
    let raised = held
        .first()
        .is_some_and(|first| first.z > seed.z + lift.tolerance_mm);
    if !raised {
        held.drain(..1);
    }
    held
}

/// K5 CentreCut (feeds contract P7 commit C): the entry descent of a tool
/// that does not cut at its centre, over the drop-cutter floor of `probe`.
///
/// The zigzag of [`emit_ramp`] goes out `leg` mm along a direction and back
/// to the start column. Each sample, [`ENTRY_CLIP_SPACING_MM`] apart, takes
/// `z = max(floor, z_prev - slope * step, end.z)`: it never descends steeper
/// than `slope` (the tool's limit), never goes below the floor (no gouge)
/// and never below the target. A leg over higher terrain rises with the
/// floor and comes down again at the slope, so no leg end drops steeply.
/// The laps repeat until the start column reaches `end.z`; the last point
/// is `end`.
///
/// It tries `dir` first, then the reverse, the two normals and the four
/// diagonals: a column in a narrow valley may have room in one direction
/// only. A direction fails when the probe loses contact, when a lap does
/// not lower the start column, or after twice the laps of the plan
/// (`planned_legs`). `None` when no direction reaches the target: the
/// caller plunges and records the G-CENTRECUT warning.
#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is a separate input of the one entry plan"
)]
fn replan_descent_at_limit(
    start: &P3,
    ramp_start_z: f64,
    end: &P3,
    dir: (f64, f64),
    leg: f64,
    planned_legs: usize,
    slope: f64,
    probe: &EntrySurfaceProbe<'_>,
) -> Option<Vec<P3>> {
    let norm = dir.0.hypot(dir.1);
    if norm < 1e-12 || leg <= 0.0 || slope <= 0.0 {
        return None;
    }
    let (ux, uy) = (dir.0 / norm, dir.1 / norm);
    let d = std::f64::consts::FRAC_1_SQRT_2;
    let candidates = [
        (ux, uy),
        (-ux, -uy),
        (-uy, ux),
        (uy, -ux),
        (d * (ux - uy), d * (uy + ux)),
        (d * (ux + uy), d * (uy - ux)),
        (d * (-ux - uy), d * (-uy + ux)),
        (d * (-ux + uy), d * (-uy - ux)),
    ];
    let max_laps = planned_legs.max(2);
    let steps = crate::util::steps::steps(leg, ENTRY_CLIP_SPACING_MM)
        .unwrap_or(0)
        .max(1);
    'direction: for (cx, cy) in candidates {
        let mut out = Vec::new();
        let mut z = ramp_start_z;
        let mut start_column_z = ramp_start_z;
        for _lap in 0..max_laps {
            for (from_t, to_t) in [(0.0, 1.0), (1.0, 0.0)] {
                for k in 1..=steps {
                    let s = k as f64 / steps as f64;
                    let t = from_t + (to_t - from_t) * s;
                    let (x, y) = (start.x + cx * leg * t, start.y + cy * leg * t);
                    let Some(floor) = probe.floor_z(x, y) else {
                        continue 'direction;
                    };
                    z = floor.max(z - slope * (leg / steps as f64)).max(end.z);
                    out.push(P3::new(x, y, z));
                }
            }
            if z <= end.z + 1e-9 {
                if let Some(last) = out.last_mut() {
                    *last = *end;
                }
                return Some(out);
            }
            if z >= start_column_z - 1e-9 {
                continue 'direction;
            }
            start_column_z = z;
        }
    }
    None
}

/// Sample spacing (mm) for the entry-leg clip against the probe floor.
/// Between two samples a chord can sag below a convex surface by
/// `curvature * spacing^2 / 8`; at 0.5 mm this stays far inside the
/// sentry's 0.2 mm tolerance for any surface a cutter can follow.
pub(crate) const ENTRY_CLIP_SPACING_MM: f64 = 0.5;

/// Clip a planned entry polyline to the probe floor.
///
/// Samples each segment every [`ENTRY_CLIP_SPACING_MM`] and lifts each
/// sample to `max(planned z, floor)`. Returns the points to emit: every
/// lifted sample plus each segment's own endpoint, so an unclipped
/// polyline round-trips to exactly the legacy moves. The first point of
/// `planned` is the current tool position — it seeds the sampling and
/// is never emitted. Returns `None` when the probe loses surface
/// contact at any sample.
///
/// A chord between an emitted lifted point and the next emitted point
/// stays at or above the planned straight line, and every skipped
/// sample was measured at or above the floor, so the emitted path
/// never dips below a measured sample.
///
/// P39, `whole_profile`: also emit the sample before a lifted run and the
/// sample after it. Without them the chord from a leg start to the first
/// lifted sample goes UP over the planned line, so no lap lowers the stock
/// under that chord, and the lap that reaches the floor takes all of it in
/// one piece (Wanaka back id 2, entry at (142.15, 43.81): 14 mm). With them
/// the path is `max(planned, floor)` at each sample, the samples of each
/// lap stand at the same XY, and a lap lowers `max(planned, floor)` by one
/// lap or less at each of them. The 3D Rough passes `true` for the legs
/// that its planner chose; every other door keeps the points it shipped
/// before P39.
#[expect(clippy::indexing_slicing, reason = "windows(2) pairs, bounded")]
fn clip_polyline_to_floor(
    planned: &[P3],
    probe: &EntrySurfaceProbe<'_>,
    whole_profile: bool,
) -> Option<Vec<P3>> {
    let mut out = Vec::new();
    // The sample before the current one: lifted, and already in `out` (the
    // first point of `planned` is the tool position).
    let mut prev_lifted = false;
    let mut prev_skipped: Option<P3> = None;
    for pair in planned.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy, dz) = (b.x - a.x, b.y - a.y, b.z - a.z);
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        let n = crate::util::steps::steps(len, ENTRY_CLIP_SPACING_MM)
            .unwrap_or(0)
            .max(1);
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let q = P3::new(a.x + dx * t, a.y + dy * t, a.z + dz * t);
            let floor = match probe.floor_z(q.x, q.y) {
                Some(f) => f,
                None => match probe.off_mesh {
                    OffMeshEntry::PlungeFallback => return None,
                    OffMeshEntry::Unconstrained => f64::NEG_INFINITY,
                },
            };
            let lifted = floor > q.z + 1e-6;
            if lifted {
                if let Some(before) = prev_skipped.take().filter(|_| whole_profile) {
                    out.push(before);
                }
                out.push(P3::new(q.x, q.y, floor));
            } else if k == n || (whole_profile && prev_lifted) {
                out.push(q);
                prev_skipped = None;
            } else {
                prev_skipped = Some(q);
            }
            prev_lifted = lifted;
        }
    }
    Some(out)
}

/// The points of one full lap of radius `radius` around `centre` at its Z,
/// after the point at `start_angle`, where the cutter stands.
fn floor_lap_points(centre: &P3, radius: f64, start_angle: f64) -> impl Iterator<Item = P3> {
    const STEPS_PER_REV: usize = 36;
    let centre = *centre;
    let step = std::f64::consts::TAU / STEPS_PER_REV as f64;
    (1..=STEPS_PER_REV).map(move |k| {
        let (sin_a, cos_a) = (start_angle + step * k as f64).sin_cos();
        P3::new(
            centre.x + radius * cos_a,
            centre.y + radius * sin_a,
            centre.z,
        )
    })
}

/// One full lap of radius `radius` around `centre` at its Z, as part of a
/// helix entry (`EntryHelix`). `from_centre` first feeds out from the
/// centre to the lap start; otherwise the cutter already stands on the lap
/// at `start_angle`. The caller returns to the centre after it.
fn emit_floor_lap(
    tp: &mut Toolpath,
    centre: &P3,
    radius: f64,
    feed: f64,
    start_angle: f64,
    from_centre: bool,
) {
    use crate::toolpath::MoveIntent;
    if from_centre {
        let (sin_a, cos_a) = start_angle.sin_cos();
        tp.feed_to_with_intent(
            P3::new(
                centre.x + radius * cos_a,
                centre.y + radius * sin_a,
                centre.z,
            ),
            feed,
            MoveIntent::EntryHelix,
        );
    }
    for q in floor_lap_points(centre, radius, start_angle) {
        tp.feed_to_with_intent(q, feed, MoveIntent::EntryHelix);
    }
    if from_centre {
        tp.feed_to_with_intent(*centre, feed, MoveIntent::EntryHelix);
    }
}

///
/// G-CENTRECUT: under the tool's limits the pitch is clamped so that each
/// 10-degree chord descends no steeper than the limit angle. Returns the
/// refusal when the helix must fall back to a plunge deeper than the
/// protrusion.
#[must_use]
pub(crate) fn emit_helix(
    tp: &mut Toolpath,
    start: &P3,
    end: &P3,
    radius: f64,
    pitch: f64,
    feed_rate: f64,
    safety: &EntrySafety<'_>,
) -> Option<NonCentreCuttingRefusal> {
    use crate::toolpath::MoveIntent;
    // The operation's ramp feed rides the helix turns; a straight feed
    // through air and the plunge fallback keep `feed_rate`.
    let ramp_feed = safety.ramp_feed.map_or(feed_rate, EntryRampFeed::mm_min);
    // Full-depth rule (operator ruling 2026-09-24): the helix takes ALL the
    // material at `pitch` per revolution, from the clearance above the
    // material top (`safety.stock_top`) down to the target. A straight feed
    // goes only through air. (Before the ruling the helix took the last
    // `ENTRY_CLEARANCE` only and fed a straight plunge above it.)
    let helix_top = rapid_to_entry_top(tp, start, end, safety, feed_rate)?;
    // G-SIMCORE (P22-0b): the pitch that keeps the core out of wood on the
    // arc a cell spends under the core (`max_helix_pitch_mm`).
    let pitch = match safety.core {
        Some(core) if radius > 0.0 => {
            pitch.min(core.max_helix_pitch_mm(radius, HELIX_STEPS_PER_REV))
        }
        _ => pitch,
    };

    let dz = helix_top - end.z;
    if dz < 0.01 || pitch < 0.01 || radius <= 0.0 {
        tp.feed_to_with_intent(*end, feed_rate, MoveIntent::EntryPlunge);
        // G-ADAPTPASSLOAD: with the floor lap asked for, the entry leaves
        // the same `radius + R` hole whether it helixed or fed down through
        // air, so a planner that stamps that hole is never ahead of it.
        if safety.helix_floor_lap && radius > 0.0 {
            emit_floor_lap(tp, end, radius, ramp_feed, 0.0, true);
        }
        return plunge_refusal(safety, end);
    }

    // One step is 10 degrees of turn and descends at most `pitch / 36`.
    // G-RAMPTERRAIN: every step is clipped up to the drop-cutter floor. The
    // descent after a lift starts from the LIFTED height, so the helix never
    // falls faster than its pitch; it takes more turns instead. On a lost
    // surface contact, fall back to the straight plunge.
    const STEPS_PER_REV: usize = HELIX_STEPS_PER_REV;
    let step_angle = std::f64::consts::TAU / STEPS_PER_REV as f64;
    let step_dz = pitch / STEPS_PER_REV as f64;
    // The bound of the loop. A floor that never lets the helix reach the
    // target (a pit narrower than the turn) stops the turns sooner, at the
    // turn that goes no deeper.
    let max_steps = crate::util::steps::steps(dz, step_dz)
        .unwrap_or(0)
        .saturating_mul(4)
        .saturating_add(2 * STEPS_PER_REV);
    let center_x = end.x;
    let center_y = end.y;
    let mut turns = Vec::new();
    let mut z = helix_top;
    for k in 1..=max_steps {
        let angle = step_angle * k as f64;
        let (sin_a, cos_a) = angle.sin_cos();
        let x = center_x + radius * cos_a;
        let y = center_y + radius * sin_a;
        let mut zq = (z - step_dz).max(end.z);
        if let Some(probe) = &safety.surface {
            match probe.floor_z(x, y) {
                Some(floor) => zq = zq.max(floor),
                None => {
                    if probe.off_mesh == OffMeshEntry::PlungeFallback {
                        tp.feed_to_with_intent(*end, feed_rate, MoveIntent::EntryPlunge);
                        return plunge_refusal(safety, end);
                    }
                }
            }
        }
        turns.push(P3::new(x, y, zq));
        z = zq;
        if z <= end.z + 1e-9 {
            break;
        }
        // Row 3k: this point is not lower than the point one turn before.
        // The next Z depends only on this Z and on the angle, and a higher
        // Z never gives a lower next Z. So no later turn goes deeper: it
        // cuts nothing. Only whole turns go away: the stop keeps the angle
        // at which the bound ends the loop. The spiral below then stays the
        // same, and so does the stock that a planner stamps from it.
        let turn_before = turns
            .len()
            .checked_sub(STEPS_PER_REV + 1)
            .and_then(|i| turns.get(i));
        if (max_steps - k).is_multiple_of(STEPS_PER_REV)
            && turn_before.is_some_and(|before| z >= before.z - 1e-9)
        {
            break;
        }
    }
    // A slope can hold the turn circle above the target for good: the floor
    // on the uphill side stays above `end.z`. Then the helix spirals in to
    // the centre at no more than its pitch per turn length, instead of
    // one steep step down to the centre.
    if z > end.z + 1e-6 {
        let last_angle = step_angle * turns.len() as f64;
        // An inward spiral of `revs` turns is about `revs * PI * radius`
        // long; half a pitch per turn keeps its slope under the helix's.
        let revs = crate::util::steps::steps(z - end.z, pitch * 0.5)
            .unwrap_or(0)
            .max(1);
        let n = revs.saturating_mul(STEPS_PER_REV);
        let z0 = z;
        // Lay the points out first, then spread the drop by arc length: the
        // steps near the centre are short, and an even drop per step would
        // make them steep.
        let mut xy = Vec::with_capacity(n);
        let mut prev = turns
            .last()
            .map_or((center_x + radius, center_y), |p| (p.x, p.y));
        let mut lens = Vec::with_capacity(n);
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let r = radius * (1.0 - t);
            let angle = last_angle + step_angle * k as f64;
            let (sin_a, cos_a) = angle.sin_cos();
            let p = (center_x + r * cos_a, center_y + r * sin_a);
            lens.push(((p.0 - prev.0).powi(2) + (p.1 - prev.1).powi(2)).sqrt());
            xy.push(p);
            prev = p;
        }
        let total: f64 = lens.iter().sum::<f64>().max(1e-9);
        let max_slope = pitch / (std::f64::consts::TAU * radius);
        let mut acc = 0.0;
        for ((x, y), len) in xy.into_iter().zip(lens) {
            acc += len;
            // The schedule, never faster than the helix slope after a lift.
            let mut zq = (z0 - (z0 - end.z) * (acc / total))
                .max(end.z)
                .max(z - len * max_slope)
                .min(z);
            if let Some(probe) = &safety.surface
                && let Some(floor) = probe.floor_z(x, y)
            {
                zq = zq.max(floor);
            }
            turns.push(P3::new(x, y, zq));
            z = zq;
        }
    }
    let reached_floor = z <= end.z + 1e-9;
    let last_angle = step_angle * turns.len() as f64;
    // G-ADAPTPASSLOAD: one more full lap at the target Z, so the floor of
    // the hole is flat out to `radius + R` (no helical step for the first
    // cut out of it to read as fresh stock).
    if safety.helix_floor_lap && reached_floor {
        turns.extend(floor_lap_points(end, radius, last_angle));
    }
    // Return to center at final Z
    turns.push(*end);
    // P40: each step is a chord of 10 degrees between two floor reads; the
    // chords hold the model through the ONE chord lift.
    let seed = P3::new(start.x, start.y, helix_top);
    let held = hold_entry_chords(seed, turns, safety);
    let planned = EntryGeometry::Helix {
        radius_mm: radius,
        pitch_mm: pitch,
    };
    let law = EntryDescentLaw::new(safety.ramp_feed, feed_rate, planned);
    law.feed(tp, seed, &held, MoveIntent::EntryHelix);
    None
}

/// The turn steps of one helix revolution: one step is 10 degrees.
pub(crate) const HELIX_STEPS_PER_REV: usize = 36;

/// Row 16e: the XY path of a helix entry about `end`: the entry column, then
/// one turn of the circle of `radius`. The Z is the Z of `end`.
pub(super) fn helix_path(end: &P3, radius: f64) -> Vec<P3> {
    let turn = (0..=HELIX_STEPS_PER_REV).map(|k| {
        let angle = std::f64::consts::TAU * k as f64 / HELIX_STEPS_PER_REV as f64;
        P3::new(
            end.x + radius * angle.cos(),
            end.y + radius * angle.sin(),
            end.z,
        )
    });
    std::iter::once(*end).chain(turn).collect()
}
