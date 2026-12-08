//! G-MAXDEPTH: the depth steps of a finishing op (phase B1, the `before`
//! form of `planning/multitool_2026-11-26/prep_design/index.html` section 3).
//!
//! A finishing op has no depth steps: each pass cuts to the final surface.
//! Where the stock before the op is thick, the cutter cuts too deep. This
//! kernel gives such a place extra cuts above the finish:
//!
//! 1. It takes the finish path of the op as it is. It does not change it.
//! 2. At each sample point `p` of a fed cutting move it reads
//!    `D(p) = TriDexelStock::standing_layer_mm` on the stock BEFORE the op.
//! 3. A point with `D(p) > d` gets `n(p) = ceil(D(p) / d) - 1` extra cuts.
//!    Extra cut `k` (`k = 1..n`) is the same point lifted `k x d` along +Z.
//! 4. Consecutive pieces with extra cut `k` are one run of level `k`.
//! 5. Runs nearer than `area_join_mm` are one area. The cut order
//!    ([`cut_order`]) goes by place:
//!    - area by area. The first area is the area that the finish meets
//!      first. Each next area is the area with a run start in its highest
//!      level nearest to the end of the last run cut. A tie goes to the
//!      area that the finish meets first. `ExtraRun::area` numbers the
//!      areas in this cut order.
//!    - in one area, the highest level first.
//!    - in one level of one area, by place ([`order_by_place`]): each next
//!      run is the run whose start is nearest to the end of the last run.
//!      The first run of the plan is the run of its group that the finish
//!      meets first. A tie goes to the run that the finish meets first. A
//!      run keeps the finish direction.
//!
//! Why the rule holds: at level `k` the stock under the cutter is at most
//! `(k + 1) x d` over the cutter surface of the finish point, because level
//! `k + 1` was cut at the same point, or the stock was never thicker.
//! This holds at the sample points. Between two neighbour samples of a
//! line the layer is at most `d + G`, with `G` the chord gap of the tool
//! profile ([`between_sample_gap_mm`]); a cell that enters full coverage
//! between the samples is outside that bound.
//!
//! The kernel is pure: no session type, no link code. Phase B2 calls
//! [`plan_depth_steps`] after the dressups and links the runs through the
//! shared link code (`finish::surface_link`). [`extra_cuts_toolpath`] is
//! the plain form for tests.

use crate::dexel_stock::{LayerProbe, TriDexelStock};
use crate::geo::P3;
use crate::interrupt::{CancelCheck, Cancelled, check_cancel};
use crate::stock::radial_profile::LUT_SAMPLES;
use crate::tool::MillingCutter;
use crate::toolpath::{MoveIntent, MoveType, Toolpath};

/// The inputs of the depth-step kernel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthStepParams {
    /// The max depth `d`, mm. A value that is not finite and positive gives
    /// an empty plan.
    pub max_depth_mm: f64,
    /// Runs whose XY distance is under this value are one area, mm. The
    /// design uses the cutter diameter plus the stepover.
    pub area_join_mm: f64,
    /// The safe plane of [`extra_cuts_toolpath`], mm.
    pub safe_z: f64,
    /// The feed of the extra cuts in [`extra_cuts_toolpath`], mm/min.
    pub feed_rate: f64,
    /// The plunge feed of [`extra_cuts_toolpath`], mm/min.
    pub plunge_rate: f64,
}

/// The shape of one extra-cut move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExtraShape {
    /// A straight move.
    Line,
    /// A clockwise arc; `i`, `j` are the centre offsets from the start, as
    /// in the finish move.
    ArcCw { i: f64, j: f64 },
    /// A counter-clockwise arc; `i`, `j` as for [`ExtraShape::ArcCw`].
    ArcCcw { i: f64, j: f64 },
}

/// One fed move of an extra cut: a part of one finish move, lifted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtraMove {
    /// The index of the finish move in the finish `Toolpath`.
    pub finish_move: usize,
    /// The start parameter on the finish move (0 = its start, 1 = its end).
    pub t_start: f64,
    /// The end parameter on the finish move.
    pub t_end: f64,
    /// The lifted start: `finish_point_at(.., t_start)` plus the lift on Z.
    pub start: P3,
    /// The lifted end: `finish_point_at(.., t_end)` plus the lift on Z.
    pub end: P3,
    /// A line, or the whole arc of the finish move.
    pub shape: ExtraShape,
    /// The intent of the finish move (`FinishingCut` or `ClearingCut`).
    pub intent: MoveIntent,
}

/// One run: consecutive extra-cut moves at one level.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraRun {
    /// The extra cut `k` (1 = the lowest level, over the finish).
    pub level: u32,
    /// The area index, in cut order (0 = the first area cut).
    pub area: u32,
    /// The lift over the finish, mm: `level x d`.
    pub lift_mm: f64,
    /// The fed moves of the run, in finish order. The end of each move is
    /// the start of the next.
    pub moves: Vec<ExtraMove>,
}

/// What the kernel found.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DepthStepReport {
    /// The points where the kernel read `D`.
    pub sampled_points: usize,
    /// The points with `D > d` (one extra cut or more).
    pub flagged_points: usize,
    /// The runs of the plan.
    pub runs: usize,
    /// The areas of the plan.
    pub areas: usize,
    /// The highest extra cut `k` of the plan, 0 when there is none.
    pub highest_level: u32,
    /// The fed length of all extra cuts, mm (3D length).
    pub fed_length_mm: f64,
    /// The largest `D` read, mm.
    pub thickest_mm: f64,
    /// The sample spacing along a move, mm (the stock cell size).
    pub sample_spacing_mm: f64,
    /// The count tolerance, mm ([`level_epsilon_mm`]).
    pub level_epsilon_mm: f64,
}

/// The plan: the runs in cut order and the report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DepthStepPlan {
    /// The runs in cut order. All of them come before the finish.
    pub runs: Vec<ExtraRun>,
    /// What the kernel found.
    pub report: DepthStepReport,
}

/// The tolerance of the level count, mm: `2 x f32::EPSILON x M`, where `M`
/// is the largest Z magnitude of the stock box (at least 1 mm).
///
/// Derivation. The dexel rays hold `f32` values. The reading `D` is the
/// difference of a stored top and a cutter surface, and each one is one
/// `f32` rounding of a value of magnitude `M` or less. One rounding is at
/// most half of one `f32` step, and one `f32` step at `M` is at most
/// `f32::EPSILON x M`. The subtraction adds at most half a step. So `D`
/// is within `1.5 x f32::EPSILON x M` of its exact value. A `D` that is
/// `k x d` in exact arithmetic then does not add a level.
#[must_use]
pub fn level_epsilon_mm(stock: &TriDexelStock) -> f64 {
    let bbox = &stock.stock_bbox;
    let magnitude = bbox.min.z.abs().max(bbox.max.z.abs()).max(1.0);
    2.0 * f64::from(f32::EPSILON) * magnitude
}

/// The number of extra cuts for a layer `layer_mm` at max depth `d`:
/// `ceil((D - eps) / d) - 1`, and 0 when `D <= d + eps`.
#[must_use]
pub fn extra_cut_count(layer_mm: f64, max_depth_mm: f64, eps_mm: f64) -> u32 {
    if !(max_depth_mm.is_finite() && max_depth_mm > 0.0) || !layer_mm.is_finite() {
        return 0;
    }
    if layer_mm <= max_depth_mm + eps_mm {
        return 0;
    }
    let levels = ((layer_mm - eps_mm) / max_depth_mm).ceil() - 1.0;
    if levels >= f64::from(u32::MAX) {
        u32::MAX
    } else if levels > 0.0 {
        levels as u32
    } else {
        0
    }
}

/// The moves whose points the kernel reads: the fed cutting moves of the
/// finish. Rapids, links, leads, entries and retracts are not read.
fn is_fed_cut(intent: MoveIntent) -> bool {
    match intent {
        MoveIntent::FinishingCut | MoveIntent::ClearingCut => true,
        MoveIntent::Drilling
        | MoveIntent::EntryPlunge
        | MoveIntent::EntryApproach
        | MoveIntent::EntryHelix
        | MoveIntent::EntryRamp
        | MoveIntent::Linking
        | MoveIntent::Retract
        | MoveIntent::LeadIn
        | MoveIntent::LeadOut
        | MoveIntent::ObstacleClearance
        | MoveIntent::Unknown => false,
    }
}

/// The point at parameter `t` (0..1) of a straight move from `a` to `b`.
/// `t = 0` gives `a` and `t = 1` gives `b`, bit for bit.
fn lerp(a: P3, b: P3, t: f64) -> P3 {
    let s = 1.0 - t;
    P3::new(a.x * s + b.x * t, a.y * s + b.y * t, a.z * s + b.z * t)
}

/// The XY sweep of an arc, radians: positive counter-clockwise. A full
/// circle when the start and the end have the same XY.
fn arc_sweep(start: P3, end: P3, i: f64, j: f64, clockwise: bool) -> (f64, f64, f64) {
    let (cx, cy) = (start.x + i, start.y + j);
    let a0 = (start.y - cy).atan2(start.x - cx);
    let a1 = (end.y - cy).atan2(end.x - cx);
    let tau = std::f64::consts::TAU;
    let same_xy = (end.x - start.x).abs() < 1e-12 && (end.y - start.y).abs() < 1e-12;
    let sweep = if clockwise {
        let mut s = a1 - a0;
        while s >= 0.0 {
            s -= tau;
        }
        if same_xy { -tau } else { s }
    } else {
        let mut s = a1 - a0;
        while s <= 0.0 {
            s += tau;
        }
        if same_xy { tau } else { s }
    };
    (a0, sweep, i.hypot(j))
}

/// The point at parameter `t` (0..1) of an arc. Z changes linearly with the
/// angle. `t = 0` gives `start` and `t = 1` gives `end`, bit for bit.
fn arc_point(start: P3, end: P3, i: f64, j: f64, clockwise: bool, t: f64) -> P3 {
    if t <= 0.0 {
        return start;
    }
    if t >= 1.0 {
        return end;
    }
    let (a0, sweep, radius) = arc_sweep(start, end, i, j, clockwise);
    let a = a0 + sweep * t;
    P3::new(
        start.x + i + radius * a.cos(),
        start.y + j + radius * a.sin(),
        start.z + (end.z - start.z) * t,
    )
}

/// The 3D length of an arc.
fn arc_length(start: P3, end: P3, i: f64, j: f64, clockwise: bool) -> f64 {
    let (_, sweep, radius) = arc_sweep(start, end, i, j, clockwise);
    (radius * sweep).hypot(end.z - start.z)
}

/// The start of move `index`: the target of the move before it. The first
/// move of a toolpath has no start; its target stands in.
fn move_start(finish: &Toolpath, index: usize) -> Option<P3> {
    let this = finish.moves.get(index)?;
    Some(match index.checked_sub(1) {
        Some(prev) => finish.moves.get(prev).map_or(this.target, |m| m.target),
        None => this.target,
    })
}

/// The point at parameter `t` on finish move `index` (0 = its start, 1 =
/// its end). A rapid or a line is straight; an arc follows its arc. `None`
/// when the index is out of range. The lifted points of the plan are this
/// point plus `level x d` on Z.
#[must_use]
pub fn finish_point_at(finish: &Toolpath, index: usize, t: f64) -> Option<P3> {
    let mv = finish.moves.get(index)?;
    let start = move_start(finish, index)?;
    Some(match mv.move_type {
        MoveType::Rapid | MoveType::Linear { .. } => lerp(start, mv.target, t),
        MoveType::ArcCW { i, j, .. } => arc_point(start, mv.target, i, j, true, t),
        MoveType::ArcCCW { i, j, .. } => arc_point(start, mv.target, i, j, false, t),
    })
}

fn lifted(p: P3, lift_mm: f64) -> P3 {
    P3::new(p.x, p.y, p.z + lift_mm)
}

/// One piece of a fed move: a line part between two sample points, or a
/// whole arc. Its level is the largest count at its sample points.
struct Piece {
    finish_move: usize,
    t_start: f64,
    t_end: f64,
    shape: ExtraShape,
    intent: MoveIntent,
    level: u32,
    /// The pieces of the area-test samples along the piece: 1 for a line
    /// part (its two ends), the arc sample count for an arc.
    area_steps: usize,
}

/// The reading at one point.
struct Reader<'a> {
    probe: LayerProbe<'a>,
    max_depth_mm: f64,
    eps_mm: f64,
    report: DepthStepReport,
}

impl Reader<'_> {
    fn count_at(&mut self, p: P3) -> u32 {
        let layer = self.probe.layer_mm(p);
        self.report.sampled_points += 1;
        if layer > self.report.thickest_mm {
            self.report.thickest_mm = layer;
        }
        let n = extra_cut_count(layer, self.max_depth_mm, self.eps_mm);
        if n > 0 {
            self.report.flagged_points += 1;
        }
        n
    }
}

/// The sample count of a move of `length_mm` at `spacing_mm`: one piece per
/// spacing or less, at least one.
fn piece_count(length_mm: f64, spacing_mm: f64) -> usize {
    let n = (length_mm / spacing_mm).ceil();
    if n.is_finite() && n >= 1.0 {
        n as usize
    } else {
        1
    }
}

/// The pieces of one fed move, with their levels.
fn pieces_of_move(
    reader: &mut Reader<'_>,
    finish: &Toolpath,
    index: usize,
    spacing_mm: f64,
) -> Vec<Piece> {
    let (Some(mv), Some(start)) = (finish.moves.get(index), move_start(finish, index)) else {
        return Vec::new();
    };
    let end = mv.target;
    match mv.move_type {
        MoveType::Rapid => Vec::new(),
        MoveType::Linear { .. } => {
            let m = piece_count((end - start).norm(), spacing_mm);
            let ts: Vec<f64> = (0..=m)
                .map(|i| if i == m { 1.0 } else { i as f64 / m as f64 })
                .collect();
            let counts: Vec<u32> = ts
                .iter()
                .map(|&t| reader.count_at(lerp(start, end, t)))
                .collect();
            ts.windows(2)
                .zip(counts.windows(2))
                .filter_map(|(t, n)| match (t, n) {
                    ([t0, t1], [n0, n1]) => Some(Piece {
                        finish_move: index,
                        t_start: *t0,
                        t_end: *t1,
                        shape: ExtraShape::Line,
                        intent: mv.intent,
                        level: (*n0).max(*n1),
                        area_steps: 1,
                    }),
                    _ => None,
                })
                .collect()
        }
        MoveType::ArcCW { i, j, .. } | MoveType::ArcCCW { i, j, .. } => {
            let clockwise = matches!(mv.move_type, MoveType::ArcCW { .. });
            let m = piece_count(arc_length(start, end, i, j, clockwise), spacing_mm);
            let points: Vec<P3> = (0..=m)
                .map(|k| {
                    let t = if k == m { 1.0 } else { k as f64 / m as f64 };
                    arc_point(start, end, i, j, clockwise, t)
                })
                .collect();
            let level = points.iter().map(|&p| reader.count_at(p)).fold(0, u32::max);
            let shape = if clockwise {
                ExtraShape::ArcCw { i, j }
            } else {
                ExtraShape::ArcCcw { i, j }
            };
            vec![Piece {
                finish_move: index,
                t_start: 0.0,
                t_end: 1.0,
                shape,
                intent: mv.intent,
                level,
                area_steps: m,
            }]
        }
    }
}

/// A run before the area grouping: its moves, its points and the place
/// where the finish first meets it.
struct DraftRun {
    level: u32,
    lift_mm: f64,
    moves: Vec<ExtraMove>,
    points: Vec<P3>,
    first_meet: (usize, f64),
}

/// The runs of one chain of consecutive fed pieces, every level.
fn runs_of_chain(finish: &Toolpath, chain: &[Piece], max_depth_mm: f64, out: &mut Vec<DraftRun>) {
    let top = chain.iter().map(|p| p.level).max().unwrap_or(0);
    for level in 1..=top {
        let lift_mm = f64::from(level) * max_depth_mm;
        let mut current: Option<DraftRun> = None;
        for piece in chain {
            if piece.level < level {
                if let Some(run) = current.take() {
                    out.push(run);
                }
                continue;
            }
            let run = current.get_or_insert_with(|| DraftRun {
                level,
                lift_mm,
                moves: Vec::new(),
                points: Vec::new(),
                first_meet: (piece.finish_move, piece.t_start),
            });
            for k in 0..=piece.area_steps {
                let t = if k == piece.area_steps {
                    piece.t_end
                } else {
                    piece.t_start
                        + (piece.t_end - piece.t_start) * (k as f64 / piece.area_steps as f64)
                };
                if let Some(p) = finish_point_at(finish, piece.finish_move, t) {
                    run.points.push(p);
                }
            }
            // A line piece that continues the last line part of the same
            // finish move extends it: the lifted points stay on the move.
            if let Some(last) = run.moves.last_mut()
                && last.finish_move == piece.finish_move
                && last.shape == ExtraShape::Line
                && piece.shape == ExtraShape::Line
                && last.t_end == piece.t_start
                && let Some(end) = finish_point_at(finish, piece.finish_move, piece.t_end)
            {
                last.t_end = piece.t_end;
                last.end = lifted(end, lift_mm);
                continue;
            }
            let (Some(a), Some(b)) = (
                finish_point_at(finish, piece.finish_move, piece.t_start),
                finish_point_at(finish, piece.finish_move, piece.t_end),
            ) else {
                continue;
            };
            run.moves.push(ExtraMove {
                finish_move: piece.finish_move,
                t_start: piece.t_start,
                t_end: piece.t_end,
                start: lifted(a, lift_mm),
                end: lifted(b, lift_mm),
                shape: piece.shape,
                intent: piece.intent,
            });
        }
        if let Some(run) = current.take() {
            out.push(run);
        }
    }
}

/// Union-find over the runs.
struct Groups {
    parent: Vec<usize>,
}

impl Groups {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while let Some(&p) = self.parent.get(x) {
            if p == x {
                break;
            }
            let grand = self.parent.get(p).copied().unwrap_or(p);
            if let Some(slot) = self.parent.get_mut(x) {
                *slot = grand;
            }
            x = p;
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return;
        }
        // The smaller root wins, so the grouping does not depend on the
        // order of the calls.
        let (keep, drop) = if ra < rb { (ra, rb) } else { (rb, ra) };
        if let Some(slot) = self.parent.get_mut(drop) {
            *slot = keep;
        }
    }
}

/// One point of a run in an area bucket: the run index, X and Y.
type BucketPoint = (usize, f64, f64);

/// The group of a run in the cut order: the area, then the level (highest
/// first). The groups go in key order; in one group the runs go by place.
type GroupKey = (u32, std::cmp::Reverse<u32>);

/// One run of a group: the place where the finish first meets it (move
/// index, parameter) and the run.
type GroupMember = ((usize, f64), ExtraRun);

/// The XY start and the XY end of one run.
pub type RunEnds = ((f64, f64), (f64, f64));

/// Join the runs whose points are nearer than `join_mm` in XY. The points
/// of a run are at most one sample spacing apart, so the test reads the
/// polyline distance to within one spacing.
fn group_runs(
    runs: &[DraftRun],
    join_mm: f64,
    cancel: &dyn CancelCheck,
) -> Result<Groups, Cancelled> {
    let mut groups = Groups::new(runs.len());
    if !(join_mm.is_finite() && join_mm > 0.0) {
        return Ok(groups);
    }
    let key = |p: &P3| {
        (
            (p.x / join_mm).floor() as i64,
            (p.y / join_mm).floor() as i64,
        )
    };
    let mut buckets: std::collections::BTreeMap<(i64, i64), Vec<BucketPoint>> =
        std::collections::BTreeMap::new();
    for (r, run) in runs.iter().enumerate() {
        for p in &run.points {
            let entry = buckets.entry(key(p)).or_default();
            // One point of a run per bucket and position is enough.
            if entry
                .last()
                .is_some_and(|&(q, x, y)| q == r && x == p.x && y == p.y)
            {
                continue;
            }
            entry.push((r, p.x, p.y));
        }
    }
    let join_sq = join_mm * join_mm;
    for (&(bx, by), here) in &buckets {
        check_cancel(cancel)?;
        for dx in -1..=1_i64 {
            for dy in -1..=1_i64 {
                let Some(there) = buckets.get(&(bx + dx, by + dy)) else {
                    continue;
                };
                for &(ra, xa, ya) in here {
                    for &(rb, xb, yb) in there {
                        if ra == rb {
                            continue;
                        }
                        let (ex, ey) = (xa - xb, ya - yb);
                        if ex * ex + ey * ey < join_sq && groups.find(ra) != groups.find(rb) {
                            groups.union(ra, rb);
                        }
                    }
                }
            }
        }
    }
    Ok(groups)
}

/// G-MAXDEPTH: plan the extra cuts of a finish path (the `before` form).
///
/// - `finish`: the final toolpath of the op. The kernel reads it and does
///   not change it.
/// - `prior`: the stock before the op. The kernel reads `D` on it with
///   [`TriDexelStock::standing_layer_mm`].
/// - `cutter`: the tool of the op. The kernel builds its cut table
///   (`tool::body::cut_table`), the table that the simulation stamps with.
///
/// Which points: the fed cutting moves (`MoveIntent::FinishingCut` and
/// `ClearingCut`, a line or an arc). The kernel samples a line at a spacing
/// of one stock cell (`prior.z_grid.cell_size`) and splits it: a piece
/// between two sample points takes the larger count of its two ends, so a
/// run extends one spacing past its last thick sample point on each side.
/// An arc is lifted whole: its level is the largest count over its sample
/// points. A move of any other intent ends a run.
///
/// The count tolerance is [`level_epsilon_mm`].
///
/// # Errors
///
/// [`Cancelled`] when `cancel` fires.
pub fn plan_depth_steps(
    finish: &Toolpath,
    prior: &TriDexelStock,
    cutter: &dyn MillingCutter,
    params: &DepthStepParams,
    cancel: &dyn CancelCheck,
) -> Result<DepthStepPlan, Cancelled> {
    let spacing_mm = prior.z_grid.cell_size;
    let eps_mm = level_epsilon_mm(prior);
    let d = params.max_depth_mm;
    let mut plan = DepthStepPlan::default();
    plan.report.sample_spacing_mm = spacing_mm;
    plan.report.level_epsilon_mm = eps_mm;
    if !(d.is_finite() && d > 0.0 && spacing_mm.is_finite() && spacing_mm > 0.0) {
        return Ok(plan);
    }
    let lut = crate::tool::body::cut_table(cutter, LUT_SAMPLES);
    let mut reader = Reader {
        probe: LayerProbe::new(prior, &lut),
        max_depth_mm: d,
        eps_mm,
        report: plan.report,
    };

    let mut drafts: Vec<DraftRun> = Vec::new();
    let mut chain: Vec<Piece> = Vec::new();
    for (index, mv) in finish.moves.iter().enumerate() {
        check_cancel(cancel)?;
        if !(mv.move_type.is_cutting() && is_fed_cut(mv.intent)) {
            runs_of_chain(finish, &chain, d, &mut drafts);
            chain.clear();
            continue;
        }
        chain.extend(pieces_of_move(&mut reader, finish, index, spacing_mm));
    }
    runs_of_chain(finish, &chain, d, &mut drafts);
    let mut report = reader.report;

    // The areas, numbered in the order the finish first meets them.
    let mut groups = group_runs(&drafts, params.area_join_mm, cancel)?;
    let roots: Vec<usize> = (0..drafts.len()).map(|r| groups.find(r)).collect();
    let mut root_meet: std::collections::BTreeMap<usize, (usize, f64)> =
        std::collections::BTreeMap::new();
    for (run, &root) in drafts.iter().zip(&roots) {
        let meet = root_meet.entry(root).or_insert(run.first_meet);
        if (run.first_meet.0, run.first_meet.1).partial_cmp(&(meet.0, meet.1))
            == Some(std::cmp::Ordering::Less)
        {
            *meet = run.first_meet;
        }
    }
    let mut ordered_roots: Vec<(usize, (usize, f64))> = root_meet.into_iter().collect();
    ordered_roots.sort_by(|a, b| {
        a.1.0
            .cmp(&b.1.0)
            .then(a.1.1.total_cmp(&b.1.1))
            .then(a.0.cmp(&b.0))
    });
    let area_of_root: std::collections::BTreeMap<usize, u32> = ordered_roots
        .iter()
        .enumerate()
        .map(|(area, (root, _))| (*root, u32::try_from(area).unwrap_or(u32::MAX)))
        .collect();

    let mut groups: std::collections::BTreeMap<GroupKey, Vec<GroupMember>> =
        std::collections::BTreeMap::new();
    for (draft, root) in drafts.into_iter().zip(roots) {
        if draft.moves.is_empty() {
            continue;
        }
        // The area that the finish meets first is area 0 here. The cut
        // order below numbers the areas again.
        let area = area_of_root.get(&root).copied().unwrap_or(u32::MAX);
        let run = ExtraRun {
            level: draft.level,
            area,
            lift_mm: draft.lift_mm,
            moves: draft.moves,
        };
        groups
            .entry((area, std::cmp::Reverse(draft.level)))
            .or_default()
            .push((draft.first_meet, run));
    }
    // The areas in the order the finish first meets them; in each area the
    // groups from the highest level down; in each group the runs in the
    // finish order (the index is the tie rule of `order_by_place`).
    let mut areas: Vec<Vec<Vec<ExtraRun>>> = Vec::new();
    let mut last_area: Option<u32> = None;
    for ((area, _), mut members) in groups {
        check_cancel(cancel)?;
        members.sort_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)));
        let runs: Vec<ExtraRun> = members.into_iter().map(|(_, run)| run).collect();
        match areas.last_mut() {
            Some(groups_of_area) if last_area == Some(area) => groups_of_area.push(runs),
            Some(_) | None => areas.push(vec![runs]),
        }
        last_area = Some(area);
    }
    let ends_of = |run: &ExtraRun| -> RunEnds {
        (
            run.moves
                .first()
                .map_or((0.0, 0.0), |m| (m.start.x, m.start.y)),
            run.moves.last().map_or((0.0, 0.0), |m| (m.end.x, m.end.y)),
        )
    };
    let places: Vec<Vec<Vec<RunEnds>>> = areas
        .iter()
        .map(|groups| {
            groups
                .iter()
                .map(|runs| runs.iter().map(ends_of).collect())
                .collect()
        })
        .collect();
    check_cancel(cancel)?;
    let sequence = cut_order(&places);
    // Take the runs out in the cut order. The areas get their numbers in
    // that order: 0 is the first area cut.
    let mut slots: Vec<Vec<Vec<Option<ExtraRun>>>> = areas
        .into_iter()
        .map(|groups| {
            groups
                .into_iter()
                .map(|runs| runs.into_iter().map(Some).collect())
                .collect()
        })
        .collect();
    let mut area_number: Vec<Option<u32>> = vec![None; slots.len()];
    let mut next_number = 0_u32;
    let mut runs: Vec<ExtraRun> = Vec::with_capacity(sequence.len());
    for (a, g, m) in sequence {
        let Some(mut run) = slots
            .get_mut(a)
            .and_then(|groups| groups.get_mut(g))
            .and_then(|members| members.get_mut(m))
            .and_then(Option::take)
        else {
            continue;
        };
        let number = match area_number.get_mut(a) {
            Some(Some(number)) => *number,
            Some(slot @ None) => {
                let number = next_number;
                next_number = next_number.saturating_add(1);
                *slot = Some(number);
                number
            }
            None => u32::MAX,
        };
        run.area = number;
        runs.push(run);
    }

    report.runs = runs.len();
    report.areas = usize::try_from(next_number).unwrap_or(usize::MAX);
    report.highest_level = runs.iter().map(|r| r.level).max().unwrap_or(0);
    report.fed_length_mm = runs
        .iter()
        .flat_map(|r| r.moves.iter())
        .map(extra_move_length)
        .fold(0.0, |total, len| total + len);
    plan.runs = runs;
    plan.report = report;
    Ok(plan)
}

/// G-MAXDEPTH: the cut order of the runs of a plan, by place.
///
/// `areas[a][g][m]` is run `m` of group `g` of area `a`. The areas are in
/// the order that the finish first meets them; the groups of an area go
/// from its highest level down; the runs of a group are in the finish
/// order. The result is the cut order as `(a, g, m)`.
///
/// - The first area is area 0 (the area that the finish meets first).
/// - Each next area is the area with a run start in its FIRST group
///   nearest to the end of the last run cut. A tie goes to the lowest area
///   index (the area that the finish meets first).
/// - In an area the groups go in their order (rule 1: each higher level is
///   complete before a lower level starts). Each group goes by
///   [`order_by_place`] from the end of the last run cut.
///
/// The area search is the shared picker `geometry::nn_order::NearestPicker`
/// with the area as the owner and one point per run start of its first
/// group. The build is O(n) for n runs, and one query is O(1) expected,
/// so the whole order costs O(n) expected.
#[must_use]
pub fn cut_order(areas: &[Vec<Vec<RunEnds>>]) -> Vec<(usize, usize, usize)> {
    use crate::geometry::nn_order::{Metric, NearestPicker};
    let mut picker = NearestPicker::new(Metric::EuclidSq, areas.len());
    for (a, groups) in areas.iter().enumerate() {
        for &((x, y), _) in groups.first().map_or(&[][..], Vec::as_slice) {
            picker.push(a, x, y);
        }
    }
    picker.build();
    let mut taken = vec![false; areas.len()];
    let mut sequence = Vec::new();
    let mut at: Option<(f64, f64)> = None;
    loop {
        let nearest = at
            .and_then(|(x, y)| picker.nearest(x, y))
            .map(|(a, _)| a)
            .filter(|&a| taken.get(a) == Some(&false));
        // With no position (the first area), or no answer from the picker
        // (an area with no run, or a start that is not finite), the next
        // area is the first area not taken.
        let Some(a) = nearest.or_else(|| taken.iter().position(|t| !t)) else {
            break;
        };
        picker.remove(a);
        if let Some(slot) = taken.get_mut(a) {
            *slot = true;
        }
        for (g, group) in areas
            .get(a)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .enumerate()
        {
            let starts: Vec<(f64, f64)> = group.iter().map(|r| r.0).collect();
            let ends: Vec<(f64, f64)> = group.iter().map(|r| r.1).collect();
            for m in order_by_place(&starts, &ends, at) {
                at = ends.get(m).copied().or(at);
                sequence.push((a, g, m));
            }
        }
    }
    sequence
}

/// G-MAXDEPTH: the order by place of the runs of one (area, level) group.
///
/// - `starts`, `ends`: the XY start and the XY end of each run. The index
///   is the finish order of the run.
/// - `from`: the XY end of the run before the group, or `None` for the
///   first group of the plan.
///
/// The first run is the run whose start is nearest to `from` (run 0 when
/// `from` is `None`). Each next run is the run whose start is nearest to
/// the end of the last run. A tie goes to the lowest index (the run that
/// the finish meets first), so the order is deterministic. A run is never
/// reversed.
///
/// The search is the shared picker `geometry::nn_order::NearestPicker`:
/// the build is O(n) and one query is O(1) expected on a cloud of starts,
/// so the order of n runs costs O(n) expected.
#[must_use]
pub fn order_by_place(
    starts: &[(f64, f64)],
    ends: &[(f64, f64)],
    from: Option<(f64, f64)>,
) -> Vec<usize> {
    use crate::geometry::nn_order::{Metric, NearestPicker};
    let n = starts.len();
    let mut picker = NearestPicker::new(Metric::EuclidSq, n);
    for (j, &(x, y)) in starts.iter().enumerate() {
        picker.push(j, x, y);
    }
    picker.build();
    let mut taken = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let mut at = from;
    while order.len() < n {
        let nearest = at
            .and_then(|(x, y)| picker.nearest(x, y))
            .map(|(j, _)| j)
            .filter(|&j| taken.get(j) == Some(&false));
        // With no position, or no answer from the picker (a start that is
        // not finite), the next run is the first run not taken.
        let Some(next) = nearest.or_else(|| taken.iter().position(|t| !t)) else {
            break;
        };
        picker.remove(next);
        if let Some(slot) = taken.get_mut(next) {
            *slot = true;
        }
        order.push(next);
        at = ends.get(next).copied().or(at);
    }
    order
}

/// The 3D length of one extra-cut move.
fn extra_move_length(mv: &ExtraMove) -> f64 {
    match mv.shape {
        ExtraShape::Line => (mv.end - mv.start).norm(),
        ExtraShape::ArcCw { i, j } => arc_length(mv.start, mv.end, i, j, true),
        ExtraShape::ArcCcw { i, j } => arc_length(mv.start, mv.end, i, j, false),
    }
}

/// Append the plain form of one run: a rapid at `safe_z` to over the run
/// start (`Linking`), a plunge at `plunge_rate` (`EntryPlunge`), the fed
/// moves at `feed_rate` with the intent of their finish moves, and a rapid
/// up to `safe_z` (`Retract`).
pub fn push_run(toolpath: &mut Toolpath, run: &ExtraRun, params: &DepthStepParams) {
    let (Some(first), Some(last)) = (run.moves.first(), run.moves.last()) else {
        return;
    };
    toolpath.rapid_to_with_intent(
        P3::new(first.start.x, first.start.y, params.safe_z),
        MoveIntent::Linking,
    );
    toolpath.feed_to_with_intent(first.start, params.plunge_rate, MoveIntent::EntryPlunge);
    for mv in &run.moves {
        match mv.shape {
            ExtraShape::Line => toolpath.feed_to_with_intent(mv.end, params.feed_rate, mv.intent),
            ExtraShape::ArcCw { i, j } => {
                toolpath.arc_cw_to_with_intent(mv.end, i, j, params.feed_rate, mv.intent);
            }
            ExtraShape::ArcCcw { i, j } => {
                toolpath.arc_ccw_to_with_intent(mv.end, i, j, params.feed_rate, mv.intent);
            }
        }
    }
    toolpath.rapid_to_with_intent(
        P3::new(last.end.x, last.end.y, params.safe_z),
        MoveIntent::Retract,
    );
}

/// The plain toolpath of the extra cuts, in plan order ([`push_run`] for
/// each run). An empty plan gives a toolpath with no moves. Phase B2
/// replaces the plain links with the shared link code; the runs keep the
/// data it needs.
#[must_use]
pub fn extra_cuts_toolpath(plan: &DepthStepPlan, params: &DepthStepParams) -> Toolpath {
    let mut toolpath = Toolpath::new();
    for run in &plan.runs {
        push_run(&mut toolpath, run, params);
    }
    toolpath
}

/// The largest centre distance (mm) of a cell that
/// [`TriDexelStock::standing_layer_mm`] reads, for a cutter of radius
/// `radius_mm` on cells of `cell_mm`: `R - (3 / 8) cell`.
///
/// Derivation. The query reads a cell when its 16 coverage sub-samples are
/// inside `R`. The sub-samples sit at `e = (3 / 8) cell` from the centre on
/// each axis (`stamping::SUBSAMPLE_HALF_EXTENT`, which
/// [`crate::dexel_stock::unread_rim_mm`] gives as
/// `cell (1 / sqrt 2 + e sqrt 2 / cell)`, so
/// `e = (unread_rim_mm(cell) - cell / sqrt 2) / sqrt 2`). For a centre at
/// `(u, v)` with `rho = |(u, v)|`, the sub-sample that points away from
/// the axis is at a squared distance
/// `(|u| + e)^2 + (|v| + e)^2 = rho^2 + 2 e (|u| + |v|) + 2 e^2 > (rho + e)^2`,
/// because `|u| + |v| >= rho`. So a read cell has `rho < R - e`.
#[must_use]
pub fn full_coverage_radius_mm(radius_mm: f64, cell_mm: f64) -> f64 {
    let e = (crate::dexel_stock::unread_rim_mm(cell_mm)
        - cell_mm * std::f64::consts::FRAC_1_SQRT_2)
        * std::f64::consts::FRAC_1_SQRT_2;
    (radius_mm - e).max(0.0)
}

/// The grid of [`between_sample_gap_mm`]: steps in the perpendicular
/// offset and in the chord position. The lib test
/// `the_gap_does_not_move_on_a_finer_grid` shows that twice the steps
/// change the result by under 1e-6 mm.
const GAP_GRID_STEPS: usize = 256;

/// G-MAXDEPTH: the bound `G` (mm) of the layer between two neighbour
/// sample points of the depth-step kernel, for the cut table `lut`, a
/// sample spacing of `spacing_mm` and a full-coverage radius of
/// `covered_radius_mm` (use [`full_coverage_radius_mm`]).
///
/// # The statement
///
/// Two neighbour samples `a`, `b` on one straight move, and a point
/// `m = (1 - L) a + L b`. For a cell `c` with top `T`, the layer that the
/// cell gives at the tool position `p` is
/// `V(p) = T - z(p) - g(x(p))`, where `x` is the position along the move
/// line and `g(x) = h(sqrt(d*^2 + x^2))` with `d*` the perpendicular
/// offset of the cell. `z` is linear along the move, so
/// `V(m) = (1 - L) V(a) + L V(b) + [(1 - L) g(x_a) + L g(x_b) - g(x_m)]`
/// exactly. The bracket is the chord gap of `g`; it is at least 0 when `h`
/// is convex and non-decreasing. When the query reads `c` at `a` and at
/// `b` (the cell is in full coverage at both), `V(a) <= layer(a)` and
/// `V(b) <= layer(b)`, so
/// `layer(m) <= max(layer(a), layer(b)) + G`, with `G` the largest chord
/// gap over every offset `d*`, every chord position and every `L`. A chord
/// is at most `spacing_mm` long in XY (the samples are `spacing_mm` apart
/// in 3D) and its ends lie inside `covered_radius_mm`. A shorter chord
/// inside a longer one has a smaller gap at each point (the chord of a
/// convex function lies over the chord of a sub-interval), so the
/// computation uses the longest chord that fits: `min(spacing, 2 X)` with
/// `X = sqrt(Rc^2 - d*^2)`.
///
/// # The limits
///
/// - A cell that enters full coverage between the two samples (the rim,
///   [`crate::dexel_stock::unread_rim_mm`]) is outside the bound.
/// - An arc move is outside the bound: its points are not on a line.
/// - The cut table interpolates linearly in `d^2`, so on a cone part `g`
///   can be non-convex inside one table bin; the computation takes the
///   gap of the table itself, so `G` holds for the table.
///
/// # The computation
///
/// A grid of [`GAP_GRID_STEPS`] steps in `d*` (0 to `Rc`) and in the chord
/// start (`-X` to `X - chord`). At each grid point the gap is concave in
/// `L` (a linear function minus a convex one), so a golden-section search
/// of 60 steps finds its largest value to under `1e-12` of the interval.
#[must_use]
pub fn between_sample_gap_mm(
    lut: &crate::stock::radial_profile::RadialProfileLUT,
    spacing_mm: f64,
    covered_radius_mm: f64,
) -> f64 {
    gap_on_grid(lut, spacing_mm, covered_radius_mm, GAP_GRID_STEPS)
}

fn gap_on_grid(
    lut: &crate::stock::radial_profile::RadialProfileLUT,
    spacing_mm: f64,
    covered_radius_mm: f64,
    steps: usize,
) -> f64 {
    let rc = covered_radius_mm.min(lut.radius_sq().sqrt());
    if !(spacing_mm.is_finite() && spacing_mm > 0.0 && rc.is_finite() && rc > 0.0) {
        return 0.0;
    }
    let n = steps.max(1);
    let mut best = 0.0_f64;
    for i in 0..=n {
        let d = rc * i as f64 / n as f64;
        let d_sq = d * d;
        let half = (rc * rc - d_sq).max(0.0).sqrt();
        let chord = spacing_mm.min(2.0 * half);
        if chord <= 0.0 {
            continue;
        }
        let g = |x: f64| lut.height_at_dist_sq((d_sq + x * x).min(rc * rc));
        for j in 0..=n {
            let xa = -half + (2.0 * half - chord) * j as f64 / n as f64;
            let xb = xa + chord;
            let (Some(ga), Some(gb)) = (g(xa), g(xb)) else {
                continue;
            };
            let gap = |l: f64| {
                g(xa + l * chord).map_or(f64::NEG_INFINITY, |gm| (1.0 - l) * ga + l * gb - gm)
            };
            best = best.max(golden_max(gap, 60));
        }
    }
    best
}

/// The largest value of a concave `f` on `[0, 1]` by golden-section search.
fn golden_max(f: impl Fn(f64) -> f64, iterations: usize) -> f64 {
    let ratio = (5.0_f64.sqrt() - 1.0) / 2.0;
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    let mut x1 = hi - ratio * (hi - lo);
    let mut x2 = lo + ratio * (hi - lo);
    let (mut f1, mut f2) = (f(x1), f(x2));
    for _ in 0..iterations {
        if f1 < f2 {
            lo = x1;
            x1 = x2;
            f1 = f2;
            x2 = lo + ratio * (hi - lo);
            f2 = f(x2);
        } else {
            hi = x2;
            x2 = x1;
            f2 = f1;
            x1 = hi - ratio * (hi - lo);
            f1 = f(x1);
        }
    }
    f1.max(f2).max(f(0.0)).max(f(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::radial_profile::RadialProfileLUT;
    use crate::tool::{BallEndmill, FlatEndmill};

    fn table(cutter: &dyn MillingCutter) -> RadialProfileLUT {
        crate::tool::body::cut_table(cutter, LUT_SAMPLES)
    }

    // ── The order by place (G-MAXDEPTH) ──────────────────────────────────

    /// The max depth of the order fixtures, mm.
    const ORDER_D: f64 = 2.0;
    /// The rows of each place.
    const ORDER_ROWS: usize = 4;
    /// The X span of the rows of place A and of place B, mm.
    const PLACE_A: (f64, f64) = (2.0, 6.0);
    const PLACE_B: (f64, f64) = (20.0, 24.0);
    /// The Y of the first row and the row pitch, mm.
    const ROW_Y0: f64 = 4.0;
    const ROW_PITCH: f64 = 1.0;

    /// A fresh block, top at Z 0, cells of 0.5 mm.
    fn order_block() -> TriDexelStock {
        let bbox = crate::geo::BoundingBox3 {
            min: P3::new(0.0, 0.0, -12.0),
            max: P3::new(30.0, 20.0, 0.0),
        };
        TriDexelStock::from_bounds(&bbox, 0.5)
    }

    /// The finish alternates between the two places: row 0 of A, row 0 of
    /// B, row 1 of A, and so on. Each row goes +X and is one chain. A row of
    /// A is at `z_a`, a row of B at `z_b`.
    fn alternating_finish(z_a: f64, z_b: f64) -> Toolpath {
        let mut finish = Toolpath::new();
        for row in 0..ORDER_ROWS {
            let y = ROW_Y0 + ROW_PITCH * row as f64;
            for ((x0, x1), z) in [(PLACE_A, z_a), (PLACE_B, z_b)] {
                finish.rapid_to_with_intent(P3::new(x0, y, 10.0), MoveIntent::Linking);
                finish.feed_to_with_intent(P3::new(x0, y, z), 300.0, MoveIntent::EntryPlunge);
                finish.feed_to_with_intent(P3::new(x1, y, z), 1000.0, MoveIntent::FinishingCut);
                finish.rapid_to_with_intent(P3::new(x1, y, 10.0), MoveIntent::Retract);
            }
        }
        finish
    }

    /// The join puts both places in one area: it is larger than the gap
    /// between the places (`PLACE_B.0 - PLACE_A.1`).
    fn order_plan(finish: &Toolpath) -> DepthStepPlan {
        order_plan_with_join(finish, 2.0 * (PLACE_B.0 - PLACE_A.1))
    }

    #[expect(
        clippy::expect_used,
        reason = "test: a panic is how a test reports a failure"
    )]
    fn order_plan_with_join(finish: &Toolpath, join_mm: f64) -> DepthStepPlan {
        let params = DepthStepParams {
            max_depth_mm: ORDER_D,
            area_join_mm: join_mm,
            safe_z: 10.0,
            feed_rate: 1000.0,
            plunge_rate: 300.0,
        };
        plan_depth_steps(
            finish,
            &order_block(),
            &FlatEndmill::new(2.0, 20.0),
            &params,
            &|| false,
        )
        .expect("not cancelled")
    }

    /// The XY hops from the end of each run to the start of the next.
    #[expect(
        clippy::expect_used,
        clippy::indexing_slicing,
        reason = "test: a panic is how a test reports a failure"
    )]
    fn hops(plan: &DepthStepPlan) -> Vec<f64> {
        plan.runs
            .windows(2)
            .map(|w| {
                let a = w[0].moves.last().expect("a run has a move").end;
                let b = w[1].moves.first().expect("a run has a move").start;
                (b.x - a.x).hypot(b.y - a.y)
            })
            .collect()
    }

    /// One area, one level, a finish that alternates between two places
    /// 14 mm apart. The plan cuts all rows of one place, then all rows of
    /// the other: one long hop. The finish order gives `2 x rows - 1` long
    /// hops.
    #[test]
    #[expect(
        clippy::indexing_slicing,
        reason = "test: a panic is how a test reports a failure"
    )]
    fn the_runs_of_one_level_go_by_place() {
        // D = 3 mm at d = 2 mm: one extra cut (`ceil(3 / 2) - 1`).
        let plan = order_plan(&alternating_finish(-3.0, -3.0));
        assert_eq!(plan.report.areas, 1, "{:?}", plan.report);
        assert_eq!(plan.report.highest_level, 1, "{:?}", plan.report);
        assert_eq!(plan.runs.len(), 2 * ORDER_ROWS);
        let gap = PLACE_B.0 - PLACE_A.1;
        let h = hops(&plan);
        let long = h.iter().filter(|&&d| d >= gap).count();
        assert_eq!(long, 1, "hops {h:?}");
        // Inside one place, the next row start is one row length back in X
        // and one pitch away in Y. The cross hop goes from the end of the
        // last row of A to the nearest start of B, the row with the same Y.
        let row = PLACE_A.1 - PLACE_A.0;
        let inside = row.hypot(ROW_PITCH);
        let expected = 2.0 * (ORDER_ROWS - 1) as f64 * inside + gap;
        let sum: f64 = h.iter().sum();
        assert!(
            (sum - expected).abs() < 1e-9,
            "sum {sum} expected {expected}"
        );
        // The first run is the run that the finish meets first: row 0 of A.
        let first = plan.runs[0].moves[0].start;
        assert_eq!((first.x, first.y), (PLACE_A.0, ROW_Y0));
        // Each run keeps the finish direction (+X).
        for run in &plan.runs {
            for mv in &run.moves {
                assert!(mv.end.x > mv.start.x, "a run is reversed: {mv:?}");
            }
        }
    }

    /// Rule 1: place A is deeper (two levels), place B has one level. In the
    /// area each run of level 2 comes before each run of level 1, though B
    /// is nearer to the end of the last level-2 run than the far rows of A.
    #[test]
    #[expect(
        clippy::expect_used,
        reason = "test: a panic is how a test reports a failure"
    )]
    fn each_higher_level_of_an_area_is_complete_before_a_lower_level() {
        // A: D = 5 mm, two extra cuts; B: D = 3 mm, one extra cut.
        let plan = order_plan(&alternating_finish(-5.0, -3.0));
        assert_eq!(plan.report.areas, 1, "{:?}", plan.report);
        assert_eq!(plan.report.highest_level, 2, "{:?}", plan.report);
        let levels: Vec<u32> = plan.runs.iter().map(|r| r.level).collect();
        let last_two = levels.iter().rposition(|&l| l == 2).expect("a level 2");
        let first_one = levels.iter().position(|&l| l == 1).expect("a level 1");
        assert!(last_two < first_one, "levels {levels:?}");
        assert_eq!(levels.iter().filter(|&&l| l == 2).count(), ORDER_ROWS);
        assert_eq!(levels.iter().filter(|&&l| l == 1).count(), 2 * ORDER_ROWS);
    }

    /// Three areas in a line along X: near (X 2..6), middle (X 12..16) and
    /// far (X 22..26), one row each at Y 10, gaps of 6 mm, a join of 3 mm.
    /// The finish meets them in the order near, far, middle. The plan cuts
    /// near, middle, far: each next area is the nearest to the end of the
    /// last run. The hops are the two gaps.
    #[test]
    #[expect(
        clippy::indexing_slicing,
        reason = "test: a panic is how a test reports a failure"
    )]
    fn the_next_area_is_the_nearest_area() {
        const NEAR: (f64, f64) = (2.0, 6.0);
        const MIDDLE: (f64, f64) = (12.0, 16.0);
        const FAR: (f64, f64) = (22.0, 26.0);
        const Y: f64 = 10.0;
        let mut finish = Toolpath::new();
        for (x0, x1) in [NEAR, FAR, MIDDLE] {
            finish.rapid_to_with_intent(P3::new(x0, Y, 10.0), MoveIntent::Linking);
            finish.feed_to_with_intent(P3::new(x0, Y, -3.0), 300.0, MoveIntent::EntryPlunge);
            finish.feed_to_with_intent(P3::new(x1, Y, -3.0), 1000.0, MoveIntent::FinishingCut);
            finish.rapid_to_with_intent(P3::new(x1, Y, 10.0), MoveIntent::Retract);
        }
        let gap = MIDDLE.0 - NEAR.1;
        assert_eq!(FAR.0 - MIDDLE.1, gap, "the fixture has equal gaps");
        let plan = order_plan_with_join(&finish, gap / 2.0);
        assert_eq!(plan.report.areas, 3, "{:?}", plan.report);
        assert_eq!(plan.runs.len(), 3);
        let starts: Vec<f64> = plan.runs.iter().map(|r| r.moves[0].start.x).collect();
        assert_eq!(starts, vec![NEAR.0, MIDDLE.0, FAR.0]);
        let areas: Vec<u32> = plan.runs.iter().map(|r| r.area).collect();
        assert_eq!(areas, vec![0, 1, 2], "the areas are numbered in cut order");
        let sum: f64 = hops(&plan).iter().sum();
        assert!(
            (sum - 2.0 * gap).abs() < 1e-9,
            "sum {sum}, expected {}",
            2.0 * gap
        );
    }

    #[test]
    fn the_order_by_place_is_deterministic() {
        let finish = alternating_finish(-5.0, -3.0);
        assert_eq!(order_plan(&finish), order_plan(&finish));
    }

    /// Two starts at the same distance: the lower index (the run that the
    /// finish meets first) goes first.
    #[test]
    #[expect(
        clippy::indexing_slicing,
        reason = "test: a panic is how a test reports a failure"
    )]
    fn a_tie_goes_to_the_run_the_finish_meets_first() {
        let starts = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0)];
        let ends = [(5.0, 5.0), (-5.0, 5.0), (0.0, 9.0)];
        assert_eq!(
            order_by_place(&starts, &ends, Some((0.0, 0.0))),
            vec![0, 2, 1]
        );
        // From the end (5, 5) of run 0, the starts (1, 0) and (0, 1) are at
        // the same distance (sqrt 41): the lower index goes first.
        let swapped = [(-1.0, 0.0), (1.0, 0.0), (0.0, 1.0)];
        assert_eq!(
            order_by_place(&swapped, &ends, Some((0.0, 0.0))),
            vec![0, 1, 2]
        );
        // No position: the first run is index 0.
        assert_eq!(order_by_place(&starts, &ends, None)[0], 0);
    }

    /// The cost of the order by place on one group of n runs: a square
    /// lattice of short runs in a shuffled index order. Prints the time for
    /// n = 12 500, 25 000 and 50 000.
    #[test]
    #[ignore = "instrument: prints the time of the order by place for up to 50 000 runs, and of the cut order for 50 000 runs in 5 000 areas"]
    #[expect(
        clippy::print_stderr,
        clippy::indexing_slicing,
        reason = "instrument: prints the timing table; a panic reports a failure"
    )]
    fn instrument_order_by_place_cost() {
        for n in [12_500_usize, 25_000, 50_000] {
            let side = (n as f64).sqrt().ceil() as usize;
            // A fixed permutation (a multiplier coprime to n) shuffles the
            // index order, so the finish order is not the place order.
            let mul = (1..n)
                .rev()
                .find(|m| gcd(*m, n) == 1 && *m > n / 2)
                .unwrap_or(1);
            let mut starts = vec![(0.0, 0.0); n];
            let mut ends = vec![(0.0, 0.0); n];
            for k in 0..n {
                let j = (k * mul) % n;
                let (x, y) = ((k % side) as f64 * 1.5, (k / side) as f64 * 1.5);
                starts[j] = (x, y);
                ends[j] = (x + 1.0, y);
            }
            let t = std::time::Instant::now();
            let order = order_by_place(&starts, &ends, None);
            let secs = t.elapsed().as_secs_f64();
            assert_eq!(order.len(), n);
            let hop: f64 = order
                .windows(2)
                .map(|w| {
                    let (a, b) = (ends[w[0]], starts[w[1]]);
                    (b.0 - a.0).hypot(b.1 - a.1)
                })
                .sum();
            eprintln!("order_by_place n {n}: {secs:.4} s, hop sum {hop:.1} mm");
        }
        // `cut_order`: 5 000 areas of 10 runs (two levels of 5 runs) on a
        // lattice of 10 mm, the area index order shuffled.
        let n_areas = 5_000_usize;
        let side = (n_areas as f64).sqrt().ceil() as usize;
        let mul = (1..n_areas)
            .rev()
            .find(|m| gcd(*m, n_areas) == 1 && *m > n_areas / 2)
            .unwrap_or(1);
        let mut areas: Vec<Vec<Vec<RunEnds>>> = vec![Vec::new(); n_areas];
        for k in 0..n_areas {
            let (ox, oy) = ((k % side) as f64 * 10.0, (k / side) as f64 * 10.0);
            let group = |dy: f64| -> Vec<RunEnds> {
                (0..5)
                    .map(|r| {
                        let y = oy + dy + r as f64;
                        ((ox, y), (ox + 3.0, y))
                    })
                    .collect()
            };
            areas[(k * mul) % n_areas] = vec![group(0.0), group(0.5)];
        }
        let t = std::time::Instant::now();
        let sequence = cut_order(&areas);
        let secs = t.elapsed().as_secs_f64();
        assert_eq!(sequence.len(), 10 * n_areas);
        eprintln!("cut_order 50000 runs in {n_areas} areas: {secs:.4} s");
    }

    fn gcd(a: usize, b: usize) -> usize {
        if b == 0 { a } else { gcd(b, a % b) }
    }

    #[test]
    fn a_flat_profile_has_no_gap() {
        let flat = table(&FlatEndmill::new(6.0, 20.0));
        assert_eq!(between_sample_gap_mm(&flat, 0.4, 2.9), 0.0);
    }

    /// A sphere of radius `r`: along a line at offset `d*`,
    /// `g'' = (r^2 - d*^2) / (r^2 - rho^2)^(3/2)`, largest at `d* = 0` and at
    /// the edge `rho = Rc`. A chord of length `s` whose curvature lies in
    /// `[k_lo, k_hi]` has a largest gap in `[k_lo s^2 / 8, k_hi s^2 / 8]`.
    /// The worst chord ends at `Rc`, so `k_lo = k(Rc - s)` and
    /// `k_hi = k(Rc)`. At `Rc = 0` this is the sagitta `s^2 / (8 r)`.
    #[test]
    fn a_ball_gives_the_sagitta_of_its_curvature() {
        let r = 3.0;
        let ball = table(&BallEndmill::new(2.0 * r, 20.0));
        let k = |rho: f64| r * r / (r * r - rho * rho).powf(1.5);
        let s = 0.02;
        for rc in [s, 1.5, 2.5] {
            let g = between_sample_gap_mm(&ball, s, rc);
            let lo = k((rc - s).max(0.0)) * s * s / 8.0;
            let hi = k(rc) * s * s / 8.0;
            // 2 %: the table interpolates `h` linearly in `d^2` (4096 bins
            // over `r^2`); its chords differ from the sphere's by far less.
            assert!(
                g >= 0.98 * lo && g <= 1.02 * hi,
                "rc {rc}: gap {g} outside [{lo}, {hi}]"
            );
        }
        // At Rc = s the bracket is the sagitta to second order.
        let sagitta = s * s / (8.0 * r);
        let g = between_sample_gap_mm(&ball, s, s);
        assert!(
            (g - sagitta).abs() <= 0.02 * sagitta,
            "{g} against {sagitta}"
        );
    }

    #[test]
    fn the_gap_grows_with_the_spacing() {
        let ball = table(&BallEndmill::new(6.0, 20.0));
        let rc = 2.0;
        let [a, b, c] = [0.1, 0.2, 0.4].map(|s| between_sample_gap_mm(&ball, s, rc));
        assert!(a > 0.0 && a < b && b < c, "{a} {b} {c}");
    }

    #[test]
    fn the_gap_does_not_move_on_a_finer_grid() {
        let ball = table(&BallEndmill::new(6.0, 20.0));
        let rc = full_coverage_radius_mm(3.0, 0.2);
        let coarse = gap_on_grid(&ball, 0.2, rc, GAP_GRID_STEPS);
        let fine = gap_on_grid(&ball, 0.2, rc, 2 * GAP_GRID_STEPS);
        assert!((fine - coarse).abs() < 1e-6, "{coarse} against {fine}");
    }

    #[test]
    fn the_full_coverage_radius_is_r_less_three_eighths_of_a_cell() {
        // `unread_rim_mm` is `(7 sqrt 2 / 8) cell`; less `cell / sqrt 2`
        // is `(3 sqrt 2 / 8) cell`; over `sqrt 2` is `(3 / 8) cell`.
        let rc = full_coverage_radius_mm(3.0, 0.4);
        assert!((rc - (3.0 - 0.15)).abs() < 1e-12, "{rc}");
    }
}
