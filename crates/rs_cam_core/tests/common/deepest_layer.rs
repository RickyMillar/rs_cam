//! The layer depth of an emitted toolpath, read on a grid of points.
//!
//! A point is cut or it is not, so no part of a cell can hide a thin strip.
//! The dexel stock has cells that a disc covers in part; a read of those
//! cells can lose the strip (`design_one_pass.md`, cause 2). The pattern is
//! `wall_strip_fixture_p45` of `src/adaptive3d/tests.rs`.
//!
//! The tool is a flat disc. The rules:
//!
//! - A fed move lowers each point under its disc to the lowest Z of the move
//!   over that point. The loss is `height - Z`.
//! - Consecutive vertical fed moves down at one XY are ONE move.
//! - A point counts only when it stands `tolerance` or more inside the disc
//!   edge of the move.
//! - An entry move (`EntryHelix`, `EntryRamp`) lowers the points, but its
//!   loss goes to `entry_mm`. The entries have their own rule
//!   (`a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`).
//! - A rapid lowers the points too. Its loss goes to `rapid_mm`.

#![allow(
    dead_code,
    reason = "each test binary that includes this module uses only part of it"
)]

use rs_cam_core::geo::P3;
use rs_cam_core::toolpath::{Move, MoveIntent, MoveType};

/// The longest chord of a piece of an arc (mm). The sagitta of the chord on
/// a 1 mm radius is 0.011 mm, one tenth of the default cut tolerance.
const ARC_CHORD_MM: f64 = 0.3;
/// The path step (mm) of the width read: the width of a layer is its area
/// over one step.
const WIDTH_STEP_MM: f64 = 1.0;

/// The heights of the stock on a grid of points.
#[derive(Clone, Debug)]
pub struct Points {
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
    pub nx: usize,
    pub ny: usize,
    pub top: Vec<f64>,
}

impl Points {
    /// One point in the middle of each `cell` square of the box.
    pub fn new(lo: [f64; 2], hi: [f64; 2], cell: f64, top: impl Fn(f64, f64) -> f64) -> Self {
        let count = |a: f64, b: f64| ((b - a) / cell).round() as usize;
        let mut points = Self {
            x0: lo[0],
            y0: lo[1],
            cell,
            nx: count(lo[0], hi[0]),
            ny: count(lo[1], hi[1]),
            top: Vec::new(),
        };
        points.top = (0..points.nx * points.ny)
            .map(|i| {
                let [x, y] = points.xy(i);
                top(x, y)
            })
            .collect();
        points
    }

    pub fn xy(&self, index: usize) -> [f64; 2] {
        [
            self.x0 + ((index % self.nx) as f64 + 0.5) * self.cell,
            self.y0 + ((index / self.nx) as f64 + 0.5) * self.cell,
        ]
    }

    /// The columns (or rows) whose points can be in `lo..=hi`.
    fn range(origin: f64, cell: f64, n: usize, lo: f64, hi: f64) -> std::ops::Range<usize> {
        let first = ((lo - origin) / cell - 0.5).ceil().max(0.0) as usize;
        let end = ((hi - origin) / cell - 0.5).floor() + 1.0;
        first..(end.max(0.0) as usize).min(n)
    }

    /// The wood over `floor`, in mm3. A point within `tolerance` of the floor
    /// is on the floor.
    pub fn standing(&self, floor: &[f64], tolerance: f64) -> f64 {
        let over: f64 = self
            .top
            .iter()
            .zip(floor)
            .map(|(top, floor)| top - floor)
            .filter(|over| *over > tolerance)
            .sum();
        over * self.cell * self.cell
    }

    /// The lowest Z that a disc of `radius` can cut each point to, over the
    /// model `surface` (which includes the stock to leave), with its centre
    /// where `centre_ok` permits. No centre reaches the point: infinity.
    pub fn reach_floor(
        &self,
        radius: f64,
        surface: impl Fn(f64, f64) -> f64,
        centre_ok: impl Fn(f64, f64) -> bool,
    ) -> Vec<f64> {
        let rim = (radius / self.cell).ceil() as usize + 1;
        // The centres: the points and a rim of one radius round them.
        let (cx, cy) = (self.nx + 2 * rim, self.ny + 2 * rim);
        // The models: the centres and a second rim.
        let (mx, my) = (cx + 2 * rim, cy + 2 * rim);
        let at = |i: usize, rims: usize, origin: f64| {
            origin + (i as f64 - (rims * rim) as f64 + 0.5) * self.cell
        };
        let model: Vec<f64> = (0..mx * my)
            .map(|i| surface(at(i % mx, 2, self.x0), at(i / mx, 2, self.y0)))
            .collect();
        // The disc is a set of rows; the max (or min) over a row of the
        // disc is a sliding window, so the cost is one pass for each row.
        let rows: Vec<(usize, usize)> = (0..=2 * rim)
            .filter_map(|j| {
                let dy = (j as f64 - rim as f64) * self.cell;
                let half_sq = radius * radius - dy * dy;
                (half_sq >= 0.0).then(|| (j, (half_sq.sqrt() / self.cell).floor() as usize))
            })
            .collect();
        let over = window(
            &model,
            mx,
            (cx, cy),
            rim,
            &rows,
            f64::NEG_INFINITY,
            f64::max,
        );
        let centres: Vec<f64> = over
            .iter()
            .enumerate()
            .map(|(i, &z)| {
                let ok = centre_ok(at(i % cx, 1, self.x0), at(i / cx, 1, self.y0));
                if ok { z } else { f64::INFINITY }
            })
            .collect();
        window(
            &centres,
            cx,
            (self.nx, self.ny),
            rim,
            &rows,
            f64::INFINITY,
            f64::min,
        )
    }
}

/// The `pick` of `source` under a disc of rows, for each cell of the inner
/// grid that stands `rim` cells inside `source`.
fn window(
    source: &[f64],
    source_nx: usize,
    (nx, ny): (usize, usize),
    rim: usize,
    rows: &[(usize, usize)],
    none: f64,
    pick: fn(f64, f64) -> f64,
) -> Vec<f64> {
    let mut out = vec![none; nx * ny];
    for &(j, half) in rows {
        for (y, line) in out.chunks_mut(nx).enumerate() {
            let from = (y + j) * source_nx + rim - half;
            let Some(values) = source.get(from..from + nx + 2 * half) else {
                continue;
            };
            // Block prefix and suffix picks: the window of `2 half + 1`
            // values costs two reads.
            let width = 2 * half + 1;
            let mut prefix = values.to_vec();
            let mut suffix = values.to_vec();
            for block in prefix.chunks_mut(width) {
                let mut best = none;
                for v in block {
                    best = pick(best, *v);
                    *v = best;
                }
            }
            for block in suffix.chunks_mut(width) {
                let mut best = none;
                for v in block.iter_mut().rev() {
                    best = pick(best, *v);
                    *v = best;
                }
            }
            for ((o, s), p) in line
                .iter_mut()
                .zip(&suffix)
                .zip(prefix.iter().skip(width - 1))
            {
                *o = pick(*o, pick(*s, *p));
            }
        }
    }
    out
}

/// What the layers of one toolpath are.
#[derive(Clone, Debug, Default)]
pub struct Layers {
    /// The deepest loss of a point by one fed move (mm), and the place and
    /// Z of the cutter there.
    pub deepest_mm: f64,
    pub deepest_at: [f64; 3],
    /// The index of that move in the toolpath.
    pub deepest_move: usize,
    /// The path length (mm) with a loss over the limit.
    pub over_mm: f64,
    /// The part of `over_mm` where that layer is wider than a third of the
    /// tool. The base numbers of the back rough use the same ratio (6 mm on
    /// the 18 mm tool, `design_one_pass.md`).
    pub wide_mm: f64,
    /// The widest layer over the limit (mm).
    pub widest_mm: f64,
    /// The deepest loss by an entry helix or ramp (mm).
    pub entry_mm: f64,
    /// The deepest loss by a rapid (mm).
    pub rapid_mm: f64,
    /// The indices of the moves with a loss over the limit.
    pub over_moves: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Rapid,
    Entry,
    Cut,
}

struct Piece {
    a: P3,
    b: P3,
    kind: Kind,
    index: usize,
}

impl Piece {
    fn is_vertical_descent(&self) -> bool {
        (self.b.x - self.a.x).hypot(self.b.y - self.a.y) < 1e-9 && self.b.z < self.a.z
    }
}

/// The moves as straight pieces: an arc is a set of chords, and the vertical
/// descents at one XY are one piece.
fn pieces(moves: &[Move]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut pos: Option<P3> = None;
    for (index, m) in moves.iter().enumerate() {
        let a = pos.unwrap_or(m.target);
        pos = Some(m.target);
        let kind = match (m.move_type, m.intent) {
            (MoveType::Rapid, _) => Kind::Rapid,
            (_, MoveIntent::EntryHelix | MoveIntent::EntryRamp) => Kind::Entry,
            _ => Kind::Cut,
        };
        let arc = match m.move_type {
            MoveType::ArcCW { i, j, .. } => Some((i, j, -1.0)),
            MoveType::ArcCCW { i, j, .. } => Some((i, j, 1.0)),
            MoveType::Rapid | MoveType::Linear { .. } => None,
        };
        let Some((i, j, turn)) = arc else {
            let piece = Piece {
                a,
                b: m.target,
                kind,
                index,
            };
            match out.last_mut() {
                Some(last)
                    if last.kind == kind
                        && piece.is_vertical_descent()
                        && last.is_vertical_descent() =>
                {
                    last.b = piece.b;
                }
                _ => out.push(piece),
            }
            continue;
        };
        let (cx, cy, r) = (a.x + i, a.y + j, i.hypot(j));
        let from = (a.y - cy).atan2(a.x - cx);
        let to = (m.target.y - cy).atan2(m.target.x - cx);
        let mut sweep = (to - from) * turn;
        if sweep <= 1e-9 {
            sweep += std::f64::consts::TAU;
        }
        let n = (sweep * r / ARC_CHORD_MM).ceil().max(1.0) as usize;
        let mut last = a;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let next = if k == n {
                m.target
            } else {
                let angle = from + turn * sweep * t;
                P3::new(
                    cx + r * angle.cos(),
                    cy + r * angle.sin(),
                    a.z + (m.target.z - a.z) * t,
                )
            };
            out.push(Piece {
                a: last,
                b: next,
                kind,
                index,
            });
            last = next;
        }
    }
    out
}

/// Cut `points` with `moves` of a flat disc of `radius` and read the layers.
/// `limit_mm` is one Depth/Pass plus the stay-down clearance; a loss over
/// `limit_mm + tolerance` is over the limit.
///
/// `hold_off`: a point that would take a layer over the limit from a cut
/// stays as it is. That is the stock of a rule that only holds the tool off.
pub fn replay(
    points: &mut Points,
    moves: &[Move],
    radius: f64,
    tolerance: f64,
    limit_mm: f64,
    hold_off: bool,
) -> Layers {
    let mut layers = Layers::default();
    let (r_sq, cell) = (radius * radius, points.cell);
    for piece in pieces(moves) {
        let (a, b) = (piece.a, piece.b);
        let (dx, dy, dz) = (b.x - a.x, b.y - a.y, b.z - a.z);
        let len_sq = dx * dx + dy * dy;
        let len = len_sq.sqrt();
        let steps = (len / WIDTH_STEP_MM).ceil().max(1.0) as usize;
        // For each point over the limit: the step of its first contact, and
        // its place across the path in cells.
        let mut over_points: Vec<(usize, i64)> = Vec::new();
        let rows = Points::range(
            points.y0,
            cell,
            points.ny,
            a.y.min(b.y) - radius,
            a.y.max(b.y) + radius,
        );
        let cols = Points::range(
            points.x0,
            cell,
            points.nx,
            a.x.min(b.x) - radius,
            a.x.max(b.x) + radius,
        );
        let low = a.z.min(b.z);
        for row in rows {
            let y = points.y0 + (row as f64 + 0.5) * cell;
            let line = row * points.nx;
            let Some(tops) = points
                .top
                .get_mut(line + cols.start..line + cols.end.max(cols.start))
            else {
                continue;
            };
            for (k, top) in tops.iter_mut().enumerate() {
                if *top <= low {
                    continue;
                }
                let x = points.x0 + ((cols.start + k) as f64 + 0.5) * cell;
                let (px, py) = (x - a.x, y - a.y);
                // The part of the piece with the point under the disc.
                let (t_in, t_out, near_sq) = if len_sq > 1e-18 {
                    let t = (px * dx + py * dy) / len_sq;
                    let cross = px * dy - py * dx;
                    let perp_sq = cross * cross / len_sq;
                    if perp_sq > r_sq {
                        continue;
                    }
                    let half = ((r_sq - perp_sq) / len_sq).sqrt();
                    if t + half < 0.0 || t - half > 1.0 {
                        continue;
                    }
                    let tc = t.clamp(0.0, 1.0);
                    let (ex, ey) = (px - tc * dx, py - tc * dy);
                    ((t - half).max(0.0), (t + half).min(1.0), ex * ex + ey * ey)
                } else {
                    let near_sq = px * px + py * py;
                    if near_sq > r_sq {
                        continue;
                    }
                    (0.0, 1.0, near_sq)
                };
                let z = (a.z + t_in * dz).min(a.z + t_out * dz);
                if z >= *top {
                    continue;
                }
                let loss = *top - z;
                let counts = radius - near_sq.sqrt() >= tolerance;
                let over = counts && piece.kind == Kind::Cut && loss > limit_mm + tolerance;
                if over && hold_off {
                    continue;
                }
                *top = z;
                if !counts {
                    continue;
                }
                match piece.kind {
                    Kind::Rapid => layers.rapid_mm = layers.rapid_mm.max(loss),
                    Kind::Entry => layers.entry_mm = layers.entry_mm.max(loss),
                    Kind::Cut => {
                        if loss > layers.deepest_mm {
                            layers.deepest_mm = loss;
                            layers.deepest_at = [x, y, z];
                            layers.deepest_move = piece.index;
                        }
                        if over {
                            let step = ((t_in * steps as f64) as usize).min(steps - 1);
                            let across = if len > 0.0 {
                                (px * dy - py * dx) / len
                            } else {
                                0.0
                            };
                            over_points.push((step, (across / cell).round() as i64));
                        }
                    }
                }
            }
        }
        if over_points.is_empty() {
            continue;
        }
        layers.over_moves.push(piece.index);
        over_points.sort_unstable();
        let step_mm = len / steps as f64;
        for step in over_points.chunk_by(|a, b| a.0 == b.0) {
            // The width is the smaller of two reads. The area over the path
            // length is too wide where the disc starts beside a strip that
            // lies along the path. The extent across the path is too wide
            // where a thin strip lies across it. A descent has no path: its
            // width is the area over the diameter.
            let area = step.len() as f64 * cell * cell;
            let width = if len > 0.0 {
                let across = step.chunk_by(|a, b| a.1 == b.1).count() as f64 * cell;
                across.min(area / step_mm)
            } else {
                area / (2.0 * radius)
            };
            layers.widest_mm = layers.widest_mm.max(width);
            layers.over_mm += step_mm;
            if width > 2.0 * radius / 3.0 {
                layers.wide_mm += step_mm;
            }
        }
    }
    layers
}
