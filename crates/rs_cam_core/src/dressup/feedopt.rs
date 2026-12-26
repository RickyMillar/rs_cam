//! Feed rate optimization — post-process dressup that adjusts feed rates
//! based on material engagement.
//!
//! Works as a dressup (post-processing pass) on any operation's toolpath.
//! It cuts a tri-dexel stock along the toolpath, reads the wood that each
//! move meets, and lifts the feed only as far as the peak chip stays at the
//! chip of a full cut.
//!
//! It is a feed stage of the generation (`session/compute/feed_opt.rs`). It
//! runs after the last stage that moves, adds or removes a move (G-FEEDCLIP):
//! a cut that a clip removes is not in the path that it reads.
//! # The law (G-FEEDPATH)
//!
//! A tooth at the angle `a` from the feed direction cuts a chip of
//! `fz cos(a)` (`fz` is the advance per tooth). The wood that lies nearest
//! to the feed direction sets the peak chip `fz F`, with `F` the largest
//! `cos(a)` over the wood on the front half of the tool. So the lift that
//! keeps the peak chip is `1 / F`.
//!
//! That is the law of a straight side cut, read at the foremost wood. Wood
//! on the rim at the lateral distance `y` from the path has `sin(a) = y / R`,
//! so `F = sqrt(1 - (y / R)^2)`. A side cut of the width `ae` has its
//! foremost wood at `y = R - ae`. With `ae = R - y` the shipped law
//! ([`crate::feeds::geometry::RadialThinning::Applied`], `1 / sin(psi)`,
//! `cos(psi) = 1 - ae / R = y / R`) gives `1 / F`; in fractions,
//! `ae / D = (1 - sqrt(1 - F^2)) / 2`. So this pass holds no thinning law:
//! it gives that owner the width `R - y`.
//!
//! - The width of the wood is not the measure. A centred rib of 0.2 D has
//!   `y = 0`, so its chip is the full advance and it takes no lift.
//! - Wood behind the tool centre is not cut and does not count.
//! - No wood in front along the whole move is air: the feed ceiling.
//!
//! `F` is the maximum over the whole path of the move, on the stock before
//! the move ([`TriDexelStock::front_width_mm`]). One move has one feed, so
//! the worst place of the move sets it. Before G-FEEDPATH the pass read 24
//! rim samples at the target only, so a slot that ends in a hole ran at the
//! ceiling through full wood.
//!
//! # The feed that the lift starts from (G-FEEDLIFT)
//!
//! The op feed already holds the lift for the width of the op: Suggest puts
//! it there. So the feed of a full cut is the op feed over that lift
//! ([`UnliftedFeed`], operator ruling P23d), and the feed of a move is
//!
//! `max(op feed, unlifted feed x lift of the foremost wood)`.
//!
//! The op feed is the stated feed of the op, so the pass never lowers a cut
//! below it. A lift of the op feed counts the width of the op two times: at a
//! width of 0.1 D the peak chip is then 1.67 times the chip of a full cut.
//!
//! Benefits for wood:
//! - Eliminates burn marks from lingering in light cuts
//! - Shorter cycle times on variable-engagement operations
//! - Consistent chip load → better surface finish
//!
//! **The "15-30% faster cycle times" this list used to assert is struck**
//! (L1, 2026-08-04). It carried no fixture, no baseline, no date and no
//! measurement anywhere in the repo, and it had been copied out of here into
//! `research/AI_MACHINIST_ANALYSIS_REFERENCE.md` and published to users as a
//! capability. The capability is real; the number was never measured. If a
//! number is wanted here, it needs both sides of the ratio stated — see
//! `planning/review_2026-07-29/MEASUREMENT_DOMAINS.md`.

use std::ops::Range;

use crate::budget::GridCapRole;
use crate::dexel_stock::{CONTACT_TOLERANCE_MM, StockCutDirection, TriDexelStock};
use crate::feeds::entry_rule::EntryFeedRule;
use crate::feeds::geometry::{RadialThinning, UnliftedFeed};
use crate::geo::{BoundingBox3, P3};
use crate::geometry::arc_util::linearize_arc_into;
use crate::machine::kinematics::move_length;
use crate::tool::MillingCutter;
use crate::toolpath::{Move, MoveIntent, MoveType, Toolpath};
use crate::trace::toolpath_spans::AnnotatedToolpath;

/// Parameters for feed rate optimization.
pub struct FeedOptParams {
    /// The stated cutting feed of the op (mm/min). No cut in wood gets a
    /// target below it, but the ceiling, the entry limit, the smoothing and
    /// the feed cap of a move can lower the feed.
    pub nominal_feed_rate: f64,
    /// The feed of a full cut ([`UnliftedFeed::of_op`]): the op feed over
    /// the chip thinning lift that it holds for the width of the op. The
    /// pass lifts this feed, and not the op feed, by the wood of the move.
    pub unlifted_feed: UnliftedFeed,
    /// Maximum allowed feed rate (mm/min). The operator sets this dial
    /// (`DressupConfig::feed_max_rate`), and it is the hard ceiling: no
    /// cutting move leaves this pass above it.
    ///
    /// WP21: the dial is independent of `nominal_feed_rate`, so it MAY sit
    /// below it. The ceiling wins then. The pass composes `f64::max` and
    /// `f64::min` and does not call `f64::clamp`, which panics on such a
    /// pair.
    pub max_feed_rate: f64,
    /// Maximum feed rate change per mm of travel (mm/min per mm).
    /// Prevents abrupt acceleration/deceleration. The travel is the path of
    /// the move ([`move_length`]), for an arc its arc length.
    pub ramp_rate: f64,
    /// The entry feed rule of the op ([`EntryFeedRule`], built by
    /// `EntryFeedRule::of_op`), the one owner of the entry feed. The pass
    /// lowers each move to [`EntryFeedRule::limit`] BEFORE the smoothing,
    /// so the smoothing holds the neighbours of an entry near the entry
    /// feed. A clip re-entry is the exception ([`optimize_feed_rates`]).
    /// `None`: the caller holds no op with a usable plunge rate, and
    /// no entry limit applies.
    pub entry_feed: Option<EntryFeedRule>,
}

/// The cell (mm) of the stock that the pass cuts, for a tool of `diameter`:
/// `D / 24`.
///
/// The error of the lift sets the cell. The front query counts a wood cell
/// with its full square, so it never reads too little wood. Beside a finished
/// wall it reads a cut of at most `e = sqrt(2) cell` ([`TriDexelStock::front_width_mm`]),
/// where the true width is zero. The law then gives the lift
/// `1 / sqrt(1 - (1 - 2 e / D)^2)`, and only the ratio `cell / D` counts.
/// Two limits hold that ratio:
///
/// - A ceiling of twice the stated feed (the speed gate: 3000 over 1500)
///   stays in reach beside a finished wall when
///   `e / D <= (1 - sqrt(1 - 1 / 2^2)) / 2`, so `cell <= D / 21.1`.
/// - The pass takes at most 3 % of the job time. On rivmap100 `D / 24` takes
///   1.7 % and `D / 48` takes 6 %; the time goes with `1 / cell^2`, so
///   `cell >= D / 32`.
///
/// `D / 24` holds both. `D / 12` is also safe (no move over the limit in the
/// replay of 2026-12-23), but the programs of the speed gate take longer.
fn engagement_cell_mm(diameter: f64) -> f64 {
    diameter / 24.0
}

/// The path points of the move `from` -> `mv` in `buf`, its start first.
/// The result is the margin (mm) that the front query adds to the wood for
/// the difference between the chords and the arc; `0` for a line.
///
/// An arc takes the one linearisation of the simulation
/// (`dexel_stock/simulation.rs`). Its step is the cell, on the path and on
/// the rim of the tool: one chord turns by at most `turn = cell / max(r, R)`.
/// The feed direction of a chord differs from the arc by at most `turn / 2`,
/// so wood on the rim shifts by at most `R turn / 2` across the path. The
/// chord lies at most the sagitta `r turn^2 / 8` from the arc.
///
/// A line takes pieces of at most the tool diameter `2 radius`. The pieces
/// change nothing on a level line; on a ramp each stamp then credits its own
/// depth, and a diagonal line walks a chain of small cell boxes and not one
/// large box.
fn path_points(buf: &mut Vec<P3>, from: P3, mv: &Move, radius: f64, cell: f64) -> f64 {
    let to = mv.target;
    let (i, j, clockwise) = match mv.move_type {
        MoveType::ArcCW { i, j, .. } => (i, j, true),
        MoveType::ArcCCW { i, j, .. } => (i, j, false),
        MoveType::Rapid | MoveType::Linear { .. } => {
            buf.clear();
            buf.push(from);
            let run = (to.x - from.x).hypot(to.y - from.y);
            let pieces = crate::util::steps::steps(run, 2.0 * radius).unwrap_or(1);
            for k in 1..pieces {
                buf.push(from + (to - from) * (k as f64 / pieces as f64));
            }
            buf.push(to);
            return 0.0;
        }
    };
    let r = i.hypot(j);
    let turn = cell / r.max(radius);
    linearize_arc_into(buf, from, to, i, j, clockwise, turn * r);
    radius * turn / 2.0 + r * turn * turn / 8.0
}

/// The start of the first fed move of a toolpath that begins with it: the
/// tool comes down on the target from the top of the block.
fn above(target: P3, block: &BoundingBox3) -> P3 {
    P3::new(target.x, target.y, target.z.max(block.max.z))
}

/// One axis of the grid of [`stock_under`].
struct GridSpan {
    lo: f64,
    hi: f64,
    /// The cells of the axis that stand over the block.
    block: Range<usize>,
}

impl GridSpan {
    /// The part of the block `block` that `swept` touches, both `(lo, hi)`;
    /// `None` when they do not meet.
    fn of_block(block: (f64, f64), swept: (f64, f64)) -> Option<(f64, f64)> {
        let (lo, hi) = (block.0.max(swept.0), block.1.min(swept.1));
        (lo < hi).then_some((lo, hi))
    }

    /// The span over all of `swept`. The cells over `part` (the part of the
    /// block) keep the places that they have in a grid over `part` alone: the
    /// board adds whole cells on each side. So a board cut moves no cell of
    /// the block, and no feed over it.
    fn with_board(part: Option<(f64, f64)>, swept: (f64, f64), cell: f64) -> Self {
        let cells = |mm: f64| crate::util::steps::steps(mm, cell).unwrap_or(0);
        let Some((lo, hi)) = part else {
            return Self {
                lo: swept.0,
                hi: swept.1,
                block: 0..0,
            };
        };
        let before = cells(lo - swept.0);
        Self {
            lo: lo - before as f64 * cell,
            hi: hi.max(swept.1),
            // `DexelGrid::from_bounds` puts `ceil(w / cell) + 1` cells on `w`.
            block: before..before + cells(hi - lo) + 1,
        }
    }
}

/// The stock that the fed moves of `moves` can touch: the part of `block`
/// under them, as a full block of wood, and the board beside it. `None` when
/// they touch no part of either.
///
/// The box holds the path points, plus the tool radius, plus one cell (the
/// bulge of an arc over its chord of one cell is under one cell). The cell
/// takes the cap of a transient grid ([`GridCapRole::TransientGrid`]); above
/// it the cell grows, and the margin of the front query grows with it.
///
/// The board (G-BOARDFEED). The space below the block bottom is unknown until
/// this op cuts it: the spoilboard can stand there. The front query finds no
/// wood where the grid has no column, so a cut beside the block and below its
/// bottom would read as air and leave at the ceiling. When a fed move goes
/// below the bottom, the grid covers the whole box, and a column beside the
/// block is full up to the block bottom. The pass cuts it as it cuts the
/// block, so a second pass in the same slot gets its true lift. With no such
/// move the grid is the block part alone: no cut can meet the board.
fn stock_under(moves: &[Move], block: &BoundingBox3, radius: f64) -> Option<TriDexelStock> {
    let cell = engagement_cell_mm(2.0 * radius);
    let mut swept = BoundingBox3::empty();
    let mut points = Vec::new();
    let mut prev: Option<P3> = None;
    for mv in moves {
        if mv.move_type.is_cutting() {
            let from = prev.unwrap_or_else(|| above(mv.target, block));
            let _margin = path_points(&mut points, from, mv, radius, cell);
            for &p in &points {
                swept.expand_to(p);
            }
        }
        prev = Some(mv.target);
    }
    let reach = radius + cell;
    let swept_x = (swept.min.x - reach, swept.max.x + reach);
    let swept_y = (swept.min.y - reach, swept.max.y + reach);
    let part = GridSpan::of_block((block.min.x, block.max.x), swept_x)
        .zip(GridSpan::of_block((block.min.y, block.max.y), swept_y));
    // The front query counts wood over the tool by more than the tolerance.
    if swept.min.z + CONTACT_TOLERANCE_MM >= block.min.z {
        let ((x0, x1), (y0, y1)) = part?;
        let cell = GridCapRole::TransientGrid.capped_cell(cell, x1 - x0, y1 - y0);
        let part = BoundingBox3 {
            min: P3::new(x0, y0, block.min.z),
            max: P3::new(x1, y1, block.max.z),
        };
        return Some(TriDexelStock::from_bounds(&part, cell));
    }
    let cell =
        GridCapRole::TransientGrid.capped_cell(cell, swept_x.1 - swept_x.0, swept_y.1 - swept_y.0);
    let x = GridSpan::with_board(part.map(|p| p.0), swept_x, cell);
    let y = GridSpan::with_board(part.map(|p| p.1), swept_y, cell);
    let whole = BoundingBox3 {
        min: P3::new(x.lo, y.lo, swept.min.z - cell),
        max: P3::new(x.hi, y.hi, block.max.z),
    };
    Some(TriDexelStock::from_bounds(&whole, cell).with_board_beside(
        &x.block,
        &y.block,
        block.min.z,
    ))
}

/// Apply feed rate optimization to an annotated toolpath (Phase 3h / #57).
///
/// Walks the toolpath. For each fed move it reads the foremost wood along the
/// whole path of the move on the stock before the move, sets the feed by the
/// law of the module documentation, then cuts the stock along the same path.
/// The stock starts as the full `block`: the pass sees no earlier op, so it
/// takes wood that an earlier op removed as standing (a lower feed, never a
/// higher one). The board below and beside the block is wood too
/// ([`stock_under`]).
///
/// This transform rewrites feed rates only — it does NOT change move count,
/// order, target position, `MoveType` variant (incl. arc i/j offsets), or
/// `MoveIntent`. Every move is preserved as-is except for its feed rate
/// (see [`crate::toolpath::MoveType::with_feed_rate`]). Spans pass through
/// unchanged and `spans_valid` is preserved.
///
/// Entry feeds: the pass reads the one owner,
/// [`FeedOptParams::entry_feed`] ([`EntryFeedRule::limit`]), before its
/// smoothing, as the modulator does. It holds no entry guard of its own.
/// The generation stage `EntryFeedRule::apply` runs after every dressup and
/// lowers each entry again (sentry `every_arm_obeys_the_entry_feed_rule`).
///
/// Drill moves: the pass never raises a fed `MoveIntent::Drilling` move
/// above its commanded feed. The rule exempts `Drilling`, because the drill
/// op owns that feed, so no later stage lowers a lifted drill move (sentry
/// `feedopt_caps_plunges_g_feedoptplunge::the_pass_never_raises_a_fed_drill_move`).
///
/// Clip re-entries: `clip_reentries` holds the moves that enter the wood
/// again after a clip (`ReconcileSet::clip_reentry_moves`). They keep their
/// entry limit, and the smoothing treats them as it treats a rapid: it
/// starts again at the cut after them. The clip cut one pass into parts, so
/// the feed of its own plunge is no reason to slow the cut after it. The
/// wood, the ceiling and the other cuts still limit that cut.
pub fn optimize_feed_rates(
    annotated: AnnotatedToolpath,
    cutter: &dyn MillingCutter,
    block: &BoundingBox3,
    params: &FeedOptParams,
    clip_reentries: &[Range<usize>],
) -> AnnotatedToolpath {
    let AnnotatedToolpath {
        toolpath,
        spans,
        spans_valid,
        produced,
    } = annotated;
    let result = optimize_feed_rates_inner(&toolpath, cutter, block, params, clip_reentries);
    debug_assert_eq!(
        toolpath.moves.len(),
        result.moves.len(),
        "optimize_feed_rates must preserve move count",
    );
    AnnotatedToolpath {
        toolpath: result,
        spans,
        spans_valid,
        produced,
    }
}

/// Inner feed-rate rewrite that operates on a raw `Toolpath`.
fn optimize_feed_rates_inner(
    toolpath: &Toolpath,
    cutter: &dyn MillingCutter,
    block: &BoundingBox3,
    params: &FeedOptParams,
    clip_reentries: &[Range<usize>],
) -> Toolpath {
    let radius = cutter.radius();
    // G-SIMCORE (P22-0b): the simulation's table, so the stock this pass
    // reads keeps the wood under the core of a non-centre-cutting tool.
    let lut = crate::tool::body::cut_table(cutter, crate::stock::radial_profile::LUT_SAMPLES);

    // WP21: one read of the feed range serves both arms below, so the
    // air-cut arm and the engaged arm cannot disagree about the ceiling.
    // The ceiling applies LAST, so it wins over an op feed above it.
    let ceiling = params.max_feed_rate;

    // First pass: compute optimal feed rate for each move
    let mut feed_rates: Vec<f64> = Vec::with_capacity(toolpath.moves.len());

    let mut stock = stock_under(&toolpath.moves, block, radius);
    let mut points: Vec<P3> = Vec::new();

    // The previous move's target, over EVERY move including rapids: the
    // delta that `EntryFeedRule::apply` reads.
    let mut prev_target: Option<P3> = None;

    for mv in &toolpath.moves {
        match mv.move_type {
            MoveType::Rapid => {
                feed_rates.push(0.0); // Rapids don't have feed rates
            }
            MoveType::Linear { .. } | MoveType::ArcCW { .. } | MoveType::ArcCCW { .. } => {
                let to = mv.target;

                // Read the whole path first, then cut it: the read is on the
                // stock before the move.
                let mut width = None;
                if let Some(stock) = stock.as_mut() {
                    let from = prev_target.unwrap_or_else(|| above(to, block));
                    let margin = path_points(&mut points, from, mv, radius, stock.z_grid.cell_size);
                    for (&p, &q) in points.iter().zip(points.iter().skip(1)) {
                        width = stock.front_width_mm(&lut, p, q, margin, width);
                    }
                    for (&p, &q) in points.iter().zip(points.iter().skip(1)) {
                        let down = StockCutDirection::FromTop;
                        stock.stamp_linear_segment(&lut, radius, p, q, down);
                    }
                }
                let mut adjusted = width.map_or(ceiling, |ae| {
                    let lift = RadialThinning::Applied.lift(ae, 2.0 * radius);
                    (params.unlifted_feed.mm_min() * lift)
                        .max(params.nominal_feed_rate)
                        .min(ceiling)
                });

                // Entry feeds: the limit of the one owner, before the
                // smoothing. The first move has no delta, as in `apply`.
                if let (Some(prev), Some(rule)) = (prev_target, params.entry_feed.as_ref()) {
                    let delta = [to.x - prev.x, to.y - prev.y, to.z - prev.z];
                    if let Some((limit, _)) = rule.limit(mv.move_type, mv.intent, delta) {
                        adjusted = adjusted.min(limit);
                    }
                }

                // A drill move keeps its commanded feed or a lower one. The
                // rule exempts `Drilling` (the drill op owns the feed), so
                // this pass must not lift it: no later stage lowers it.
                if mv.intent == MoveIntent::Drilling
                    && let Some(commanded) = mv.move_type.feed_rate()
                {
                    adjusted = adjusted.min(commanded);
                }

                feed_rates.push(adjusted);
            }
        }
        prev_target = Some(mv.target);
    }

    // Second pass: smooth feed rate transitions
    smooth_feed_rates(
        &mut feed_rates,
        &toolpath.moves,
        params.ramp_rate,
        clip_reentries,
    );

    // Third pass: rewrite feed rates IN PLACE on a clone of the original
    // moves. This preserves every move's `target`, `MoveType` variant
    // (incl. arc i/j offsets), AND `intent` exactly — only the feed rate
    // changes. Rebuilding via the intent-less `rapid_to`/`feed_to`/
    // `arc_*_to` builders (the old approach) silently reset every move's
    // intent to `MoveIntent::Unknown`, which is the S.1 bug this fixes.
    //
    // C38 §15: a move's own feed cap (`Move::feed_cap`) binds last, after
    // the smoothing, and only lowers. With no cap nothing changes.
    let mut output = toolpath.clone();
    for (mv, &feed) in output.moves.iter_mut().zip(feed_rates.iter()) {
        let feed = mv.feed_cap.map_or(feed, |cap| feed.min(cap));
        mv.move_type = mv.move_type.with_feed_rate(feed);
    }

    output
}

/// Smooth feed rate transitions to limit acceleration.
///
/// The rule: a feed changes by at most `ramp_rate` per mm of path. The feed
/// of a move is the feed at its end. So the feed changes from `feeds[i - 1]`
/// to `feeds[i]` over the path of move `i`, and the length of move `i`
/// limits the difference in both directions. The forward pass limits the
/// increases. The backward pass limits the decreases.
///
/// G-ARCFEED: the path is [`move_length`], the one owner of the travelled
/// length. The chord of an almost full circle is near 0, so a chord here
/// holds the whole circle near the feed of the plunge before it.
///
/// Two moves with a rapid or a clip re-entry (`apart`) between them are no
/// neighbours, and a clip re-entry is no neighbour of a cut: no limit goes
/// from one to the other.
///
/// Both passes only lower a feed, so no feed leaves above its value from the
/// first pass (the ceiling, the entry limit and the drill feed).
fn smooth_feed_rates(feeds: &mut [f64], moves: &[Move], ramp_rate: f64, apart: &[Range<usize>]) {
    if feeds.len() < 2 || ramp_rate <= 0.0 {
        return;
    }

    let mut is_apart = vec![false; feeds.len()];
    for range in apart {
        if let Some(flags) = is_apart.get_mut(range.clone()) {
            flags.fill(true);
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "i ranges over valid indices; i-1 and i+1 are checked by loop bounds"
    )]
    {
        // Forward pass: limit feed rate increases
        for i in 1..feeds.len() {
            if feeds[i] <= 0.0 || feeds[i - 1] <= 0.0 || is_apart[i] || is_apart[i - 1] {
                continue; // Skip rapids and clip re-entries
            }
            let dist = move_length(&moves[i - 1].target, &moves[i].target, moves[i].move_type);
            let max_increase = ramp_rate * dist;
            feeds[i] = feeds[i].min(feeds[i - 1] + max_increase);
        }

        // Backward pass: limit feed rate decreases
        for i in (0..feeds.len() - 1).rev() {
            if feeds[i] <= 0.0 || feeds[i + 1] <= 0.0 || is_apart[i] || is_apart[i + 1] {
                continue;
            }
            // The feed falls from feeds[i] to feeds[i + 1] on move i + 1.
            let dist = move_length(
                &moves[i].target,
                &moves[i + 1].target,
                moves[i + 1].move_type,
            );
            let max_increase = ramp_rate * dist;
            feeds[i] = feeds[i].min(feeds[i + 1] + max_increase);
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::tool::FlatEndmill;

    fn default_params() -> FeedOptParams {
        FeedOptParams {
            nominal_feed_rate: 1000.0,
            // A full cut has the lift 1.
            unlifted_feed: UnliftedFeed::at_cut(
                1000.0,
                RadialThinning::Applied,
                10.0,
                crate::feeds::engagement::EngagedDiameter::of_hint(
                    crate::feeds::ToolGeometryHint::Flat,
                    10.0,
                    10.0,
                    5.0,
                ),
            ),
            max_feed_rate: 3000.0,
            ramp_rate: 500.0, // mm/min per mm
            entry_feed: None,
        }
    }

    /// The block `0..50` in X and Y from `z_min` to `z_max`.
    fn block(z_min: f64, z_max: f64) -> BoundingBox3 {
        BoundingBox3 {
            min: P3::new(0.0, 0.0, z_min),
            max: P3::new(50.0, 50.0, z_max),
        }
    }

    /// The module law: the shipped lift at the width `R - y` is `1 / F`, and
    /// the width fraction is `(1 - sqrt(1 - F^2)) / 2`.
    #[test]
    fn the_shipped_lift_at_the_foremost_wood_is_one_over_f() {
        let r = 3.0;
        for k in 0..100 {
            let y = r * f64::from(k) / 100.0;
            let f = (1.0 - (y / r).powi(2)).sqrt();
            let ae = r - y;
            let lift = RadialThinning::Applied.lift(ae, 2.0 * r);
            assert!((lift * f - 1.0).abs() < 1e-9, "y {y}: lift {lift}, F {f}");
            let fraction = (1.0 - (1.0 - f * f).max(0.0).sqrt()) / 2.0;
            assert!((ae / (2.0 * r) - fraction).abs() < 1e-9);
        }
    }

    #[test]
    fn test_optimize_air_cut_gets_max_feed() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let params = default_params();

        // Stock with top at -10 — all material well below tool path (air cutting)
        let stock = block(-20.0, -10.0);

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, 10.0, 5.0));
        tp.feed_to(P3::new(20.0, 10.0, 5.0), 1000.0);
        tp.feed_to(P3::new(30.0, 10.0, 5.0), 1000.0);

        let result =
            optimize_feed_rates(AnnotatedToolpath::new(tp), &tool, &stock, &params, &[]).toolpath;

        // Air cutting should get max feed (or close)
        for mv in &result.moves {
            if let MoveType::Linear { feed_rate } = mv.move_type {
                assert!(
                    feed_rate >= params.nominal_feed_rate,
                    "Air cut should get at least nominal feed, got {:.0}",
                    feed_rate
                );
            }
        }
    }

    #[test]
    fn test_optimize_full_engagement_gets_nominal() {
        let tool = FlatEndmill::new(10.0, 25.0);
        let params = default_params();

        // Full block of material: Z from 0 to 10
        let stock = block(0.0, 10.0);

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, 10.0, 15.0));
        tp.feed_to(P3::new(10.0, 10.0, 5.0), 1000.0); // plunge into material
        tp.feed_to(P3::new(20.0, 10.0, 5.0), 1000.0); // full engagement cut

        let result =
            optimize_feed_rates(AnnotatedToolpath::new(tp), &tool, &stock, &params, &[]).toolpath;

        // With smoothing, feeds should stay reasonable
        for mv in &result.moves {
            if let MoveType::Linear { feed_rate } = mv.move_type {
                assert!(
                    feed_rate >= params.nominal_feed_rate,
                    "Feed should not go below the op feed, got {:.0}",
                    feed_rate
                );
                assert!(
                    feed_rate <= params.max_feed_rate,
                    "Feed should not exceed max, got {:.0}",
                    feed_rate
                );
            }
        }
    }

    #[test]
    fn optimize_feed_rates_preserves_spans() {
        use crate::trace::toolpath_spans::{Span, SpanKind};

        let tool = FlatEndmill::new(10.0, 25.0);
        let params = default_params();

        let stock = block(0.0, 10.0);

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, 10.0, 15.0));
        tp.feed_to(P3::new(10.0, 10.0, 5.0), 1000.0);
        tp.feed_to(P3::new(20.0, 10.0, 5.0), 1000.0);
        tp.feed_to(P3::new(30.0, 10.0, 5.0), 1000.0);
        let n_moves = tp.moves.len();

        let spans = vec![
            Span::new(0, n_moves, SpanKind::Operation).with_label("op"),
            Span::new(1, n_moves, SpanKind::DepthPass).with_label("pass-0"),
            Span::boundary(1, SpanKind::RapidOrderBarrier).with_label("barrier"),
        ];
        let mut annotated =
            crate::trace::toolpath_spans::AnnotatedToolpath::with_spans(tp, spans.clone());
        annotated.spans_valid = true;

        let result = optimize_feed_rates(annotated, &tool, &stock, &params, &[]);

        // Move count must be preserved (asserted internally too).
        assert_eq!(result.toolpath.moves.len(), n_moves);
        // Spans must pass through byte-identical and remain valid.
        assert_eq!(result.spans, spans);
        assert!(result.spans_valid);
    }

    #[test]
    fn optimize_feed_rates_preserves_invalid_spans_flag() {
        use crate::trace::toolpath_spans::{Span, SpanKind};

        let tool = FlatEndmill::new(10.0, 25.0);
        let params = default_params();
        let stock = block(0.0, 10.0);

        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(10.0, 10.0, 15.0));
        tp.feed_to(P3::new(10.0, 10.0, 5.0), 1000.0);
        tp.feed_to(P3::new(20.0, 10.0, 5.0), 1000.0);

        let spans = vec![Span::new(0, tp.moves.len(), SpanKind::Operation)];
        let mut annotated =
            crate::trace::toolpath_spans::AnnotatedToolpath::with_spans(tp, spans.clone());
        annotated.spans_valid = false;

        let result = optimize_feed_rates(annotated, &tool, &stock, &params, &[]);
        assert_eq!(result.spans, spans);
        assert!(!result.spans_valid);
    }

    /// S.1 regression: `optimize_feed_rates` must not clobber `MoveIntent`
    /// or any non-feed field. Before the fix, the rebuild pass re-emitted
    /// every move via the intent-less `rapid_to`/`feed_to`/`arc_cw_to`
    /// builders, silently resetting every move's intent to
    /// `MoveIntent::Unknown` — losing Retract/EntryPlunge/Linking/
    /// FinishingCut tags on the LAST dressup pass in the pipeline.
    #[test]
    fn optimize_feed_rates_preserves_move_intents_and_geometry() {
        use crate::toolpath::MoveIntent;

        let tool = FlatEndmill::new(10.0, 25.0);
        let params = default_params();
        let stock = block(0.0, 10.0);

        let mut tp = Toolpath::new();
        tp.rapid_to_with_intent(P3::new(10.0, 10.0, 15.0), MoveIntent::Linking);
        tp.feed_to_with_intent(P3::new(10.0, 10.0, 5.0), 300.0, MoveIntent::EntryPlunge);
        tp.feed_to_with_intent(P3::new(20.0, 10.0, 5.0), 1000.0, MoveIntent::FinishingCut);
        tp.arc_cw_to_with_intent(
            P3::new(25.0, 15.0, 5.0),
            5.0,
            0.0,
            1000.0,
            MoveIntent::FinishingCut,
        );
        tp.rapid_to_with_intent(P3::new(25.0, 15.0, 15.0), MoveIntent::Retract);

        // Snapshot everything except feed rate before running the pass.
        type MoveSnapshot = (
            P3,
            MoveIntent,
            std::mem::Discriminant<MoveType>,
            Option<(f64, f64)>,
        );
        let before: Vec<MoveSnapshot> = tp
            .moves
            .iter()
            .map(|mv| {
                let arc_ij = match mv.move_type {
                    MoveType::ArcCW { i, j, .. } | MoveType::ArcCCW { i, j, .. } => Some((i, j)),
                    MoveType::Rapid | MoveType::Linear { .. } => None,
                };
                (
                    mv.target,
                    mv.intent,
                    std::mem::discriminant(&mv.move_type),
                    arc_ij,
                )
            })
            .collect();

        let result =
            optimize_feed_rates(AnnotatedToolpath::new(tp), &tool, &stock, &params, &[]).toolpath;

        assert_eq!(result.moves.len(), before.len());
        for (mv, (target, intent, discr, arc_ij)) in result.moves.iter().zip(before.iter()) {
            assert_eq!(mv.target, *target, "target must be unchanged");
            assert_eq!(mv.intent, *intent, "intent must survive feed optimization");
            assert_eq!(
                std::mem::discriminant(&mv.move_type),
                *discr,
                "MoveType variant must be unchanged"
            );
            let actual_arc_ij = match mv.move_type {
                MoveType::ArcCW { i, j, .. } | MoveType::ArcCCW { i, j, .. } => Some((i, j)),
                MoveType::Rapid | MoveType::Linear { .. } => None,
            };
            assert_eq!(actual_arc_ij, *arc_ij, "arc i/j offsets must be unchanged");
        }
    }

    #[test]
    fn test_ramp_rate_limits_change() {
        let mut feeds = vec![0.0, 1000.0, 3000.0, 1000.0]; // rapid, then 3 cuts
        let moves = vec![
            Move {
                target: P3::new(0.0, 0.0, 0.0),
                move_type: MoveType::Rapid,
                intent: crate::toolpath::MoveIntent::Unknown,
                feed_cap: None,
            },
            Move {
                target: P3::new(1.0, 0.0, 0.0),
                move_type: MoveType::Linear { feed_rate: 1000.0 },
                intent: crate::toolpath::MoveIntent::Unknown,
                feed_cap: None,
            },
            Move {
                target: P3::new(2.0, 0.0, 0.0),
                move_type: MoveType::Linear { feed_rate: 3000.0 },
                intent: crate::toolpath::MoveIntent::Unknown,
                feed_cap: None,
            },
            Move {
                target: P3::new(3.0, 0.0, 0.0),
                move_type: MoveType::Linear { feed_rate: 1000.0 },
                intent: crate::toolpath::MoveIntent::Unknown,
                feed_cap: None,
            },
        ];

        smooth_feed_rates(&mut feeds, &moves, 500.0, &[]);

        // With 500 mm/min per mm ramp rate, jumping from 1000 to 3000 in 1mm
        // should be limited to 1000 + 500 = 1500
        assert!(
            feeds[2] <= 1600.0,
            "Ramp rate should limit increase: got {:.0}",
            feeds[2]
        );
    }
}
