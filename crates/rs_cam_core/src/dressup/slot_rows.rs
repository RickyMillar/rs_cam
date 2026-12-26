//! G-ZIGZAGSLOT: the slot parts of the rows of a raster.
//!
//! A raster row cuts one stepover of wood only where an earlier row cut
//! beside it. Its first row, a row that a reorder puts first, and the end
//! of a row that is longer than the row beside it, cut the full tool width.
//! The op feed holds the chip-thinning lift of the stepover, and that lift
//! is not true there: at a stepover of 0.1 D the chip is 1.67 times the top
//! of its band.
//!
//! [`cap_slot_rows`] reads the final order of the rows. It splits a row at
//! the ends of its slot parts, and it writes the feed of the true width as
//! the feed and the `feed_cap` of each slot part. Each split point is on the
//! row, so the path keeps its place.
//!
//! # The stage only lowers feeds
//!
//! No part of a split row runs faster than the feed that the row came with:
//! the other parts take that feed as their `feed_cap`. With no cap, the feed
//! optimisation could lift a part that an entry ramp cut before, and the
//! split alone would put that part above the stated feed of the op.
//!
//! The cap takes no time from a row whose slot part holds wood. One move has
//! one feed, and the foremost wood of the whole move sets it
//! (`dressup::feedopt`). Such a row has wood nearer to its axis than one
//! stepover leaves, so its lift gives at most the op feed, split or not.
//!
//! # The width of a place on a row
//!
//! Two facts bound the distance from the tool axis to the nearest wood:
//!
//! - an earlier row at the same depth or deeper, `d` mm beside this row,
//!   leaves at most `d` mm of wood across the tool;
//! - a row whose axis is `e` mm outside the block meets at most `r - e` mm.
//!
//! The width is the smaller one, else the full tool width. No other cut
//! counts: a cut that the stage does not know only removes wood, so the
//! width is never below the true one.

use std::ops::Range;

use crate::compute::catalog::RasterRows;
use crate::geo::{BoundingBox3, P3};
use crate::ops::zigzag::LATTICE_EPS;
use crate::toolpath::{Move, MoveIntent, MoveType, Toolpath};
use crate::trace::toolpath_spans::{AnnotatedToolpath, MoveRemap};
use crate::trace::transform_provenance::{Transformed, Unreconciled};

/// The facts of one op for [`cap_slot_rows`].
pub(crate) struct SlotRowParams<'a> {
    /// The scan angle (degrees) and the stepover (mm) of the raster.
    pub(crate) rows: RasterRows,
    /// The diameter (mm) that the tool engages at the depth of a row.
    pub(crate) engaged_diameter_mm: f64,
    /// The feed (mm/min) of a cut of a given width (mm).
    pub(crate) feed_at_width: &'a dyn Fn(f64) -> f64,
    /// The fresh block, in the frame of the moves.
    pub(crate) block: BoundingBox3,
    /// The step (mm) of a printed coordinate. A slot part below it is float
    /// noise between two rows: the G-code cannot hold it.
    pub(crate) print_step_mm: f64,
    /// The shortest part (mm) of a split row.
    pub(crate) shortest_part_mm: f64,
}

/// A row in the frame of the scan: `perp` across the rows, `lo..hi` along
/// them.
#[derive(Clone, Copy)]
struct Row {
    perp: f64,
    lo: f64,
    hi: f64,
    z: f64,
}

/// A slot part of a row: `start..end` (mm) from the start of the row, and
/// the largest width (mm) in it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SlotPart {
    start: f64,
    end: f64,
    width: f64,
}

/// The rows that [`RasterRows::count_rows`] finds in a toolpath.
#[cfg(feature = "test-support")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowCount {
    /// The level `ClearingCut` lines.
    pub level_cuts: usize,
    /// The ones that the slot row stage reads as rows.
    pub rows: usize,
}

impl RasterRows {
    /// THE tolerance (mm) of the scan frame: the float noise of the row
    /// lattice (`ops::zigzag::LATTICE_EPS`, in stepovers). It decides that a
    /// move is parallel to the rows, that two rows have one depth, and that
    /// a row is one stepover beside another.
    fn tolerance_mm(&self) -> f64 {
        LATTICE_EPS * self.stepover_mm
    }

    /// A point as (across the rows, along the rows).
    fn scan(&self, p: P3) -> (f64, f64) {
        let (sin, cos) = self.angle_deg.to_radians().sin_cos();
        (p.y * cos - p.x * sin, p.x * cos + p.y * sin)
    }

    /// The move `from -> m` as a row: a level cut along the scan direction.
    fn row(&self, from: P3, m: &Move) -> Option<Row> {
        let cut = matches!(m.move_type, MoveType::Linear { .. })
            && m.intent == MoveIntent::ClearingCut
            && (from.z - m.target.z).abs() <= self.tolerance_mm();
        let ((pa, a), (pb, b)) = (self.scan(from), self.scan(m.target));
        (cut && (pa - pb).abs() <= self.tolerance_mm() && a != b).then_some(Row {
            perp: pa,
            lo: a.min(b),
            hi: a.max(b),
            z: m.target.z,
        })
    }

    /// How many level cuts of `toolpath` the slot row stage reads as rows.
    /// The stage does nothing at a level cut that is not a row, with no
    /// message, so a raster op with fewer rows than level cuts is a fault of
    /// its declared angle or of a frame.
    #[cfg(feature = "test-support")]
    #[must_use]
    pub fn count_rows(&self, toolpath: &Toolpath) -> RowCount {
        let mut count = RowCount {
            level_cuts: 0,
            rows: 0,
        };
        for pair in toolpath.moves.windows(2) {
            let [from, m] = pair else { continue };
            let (from, to) = (from.target, m.target);
            let level = m.intent == MoveIntent::ClearingCut
                && matches!(m.move_type, MoveType::Linear { .. })
                && (from.z - to.z).abs() <= self.tolerance_mm()
                && (from.x, from.y) != (to.x, to.y);
            count.level_cuts += usize::from(level);
            count.rows += usize::from(self.row(from, m).is_some());
        }
        count
    }
}

impl SlotRowParams<'_> {
    fn radius(&self) -> f64 {
        self.engaged_diameter_mm / 2.0
    }

    /// The width is more than the one that the op feed is for.
    fn is_slot(&self, width: f64) -> bool {
        width > self.rows.stepover_mm + self.rows.tolerance_mm()
    }

    /// The block in the scan frame: `(across, along)`, each `lo..hi`. An
    /// angled raster gets the box round the block, which is never smaller.
    fn block_scan(&self) -> (Range<f64>, Range<f64>) {
        let (lo, hi) = (self.block.min, self.block.max);
        let corners = [(lo.x, lo.y), (hi.x, lo.y), (lo.x, hi.y), (hi.x, hi.y)]
            .map(|(x, y)| self.rows.scan(P3::new(x, y, 0.0)));
        let none = f64::INFINITY..f64::NEG_INFINITY;
        corners
            .iter()
            .fold((none.clone(), none), |(p, a), &(perp, along)| {
                (
                    p.start.min(perp)..p.end.max(perp),
                    a.start.min(along)..a.end.max(along),
                )
            })
    }

    /// The largest width (mm) that the block alone allows at `row`, and the
    /// range along the row where the front half of the tool can touch the
    /// block: one radius before it, up to its end. Below the block the board
    /// can stand, so there is no bound (G-BOARDFEED).
    fn block_bound(
        &self,
        row: &Row,
        forward: bool,
        block: &(Range<f64>, Range<f64>),
    ) -> (f64, Range<f64>) {
        if row.z < self.block.min.z {
            return (self.engaged_diameter_mm, row.lo..row.hi);
        }
        let (across, along) = block;
        let outside = (across.start - row.perp).max(row.perp - across.end);
        let r = self.radius();
        let width = if row.z >= self.block.max.z || outside >= r {
            0.0
        } else if outside > 0.0 {
            r - outside
        } else {
            self.engaged_diameter_mm
        };
        let reach = if forward {
            along.start - r..along.end
        } else {
            along.start..along.end + r
        };
        (width, reach)
    }

    /// The slot parts of `row`, from its start in the direction of travel.
    /// `earlier` holds the rows that came before it, sorted by `perp`.
    fn slot_parts(
        &self,
        row: &Row,
        forward: bool,
        earlier: &[Row],
        block: &(Range<f64>, Range<f64>),
    ) -> Vec<SlotPart> {
        let (bound, reach) = self.block_bound(row, forward, block);
        let (lo, hi) = (row.lo.max(reach.start), row.hi.min(reach.end));
        if !self.is_slot(bound) || lo >= hi {
            return Vec::new();
        }
        let tol = self.rows.tolerance_mm();
        let near = self.engaged_diameter_mm;
        let first = earlier.partition_point(|e| e.perp < row.perp - near);
        let beside: Vec<Row> = earlier
            .iter()
            .skip(first)
            .take_while(|e| e.perp <= row.perp + near)
            .filter(|e| e.z <= row.z + tol && e.lo < hi && e.hi > lo)
            .copied()
            .collect();

        // Between two neighbouring stops the set of rows beside is constant.
        let mut stops: Vec<f64> = beside
            .iter()
            .flat_map(|e| [e.lo, e.hi])
            .filter(|&v| v > lo && v < hi)
            .chain([lo, hi])
            .collect();
        stops.sort_by(f64::total_cmp);
        let mut runs: Vec<SlotPart> = Vec::new();
        for (&a, &b) in stops.iter().zip(stops.iter().skip(1)) {
            let width = beside
                .iter()
                .filter(|e| e.lo <= a && e.hi >= b)
                .map(|e| (e.perp - row.perp).abs())
                .fold(bound, f64::min);
            if b <= a || !self.is_slot(width) {
                continue;
            }
            match runs.last_mut() {
                Some(last) if last.end >= a => {
                    last.end = b;
                    last.width = last.width.max(width);
                }
                _ => runs.push(SlotPart {
                    start: a,
                    end: b,
                    width,
                }),
            }
        }
        if forward {
            for part in &mut runs {
                (part.start, part.end) = (part.start - row.lo, part.end - row.lo);
            }
        } else {
            runs.reverse();
            for part in &mut runs {
                (part.start, part.end) = (row.hi - part.end, row.hi - part.start);
            }
        }
        self.printable(runs, row.hi - row.lo)
    }

    /// Give each part, and each fast part between two of them, at least the
    /// shortest length.
    ///
    /// - A run below the print step goes.
    /// - The end of an earlier row is round. The front of the tool meets the
    ///   wood past that end `r - sqrt(r^2 - stepover^2)` before the axis
    ///   does, so each part starts that much sooner.
    /// - A short part grows, and a short fast part takes the lower feed.
    fn printable(&self, runs: Vec<SlotPart>, length: f64) -> Vec<SlotPart> {
        let shortest = self.shortest_part_mm;
        let r = self.radius();
        let ahead = r - (r * r - self.rows.stepover_mm.powi(2)).max(0.0).sqrt();
        let mut parts: Vec<SlotPart> = Vec::with_capacity(runs.len());
        for mut part in runs {
            if part.end - part.start < self.print_step_mm {
                continue;
            }
            part.start = (part.start - ahead).min(part.end - shortest).max(0.0);
            part.end = part.end.max(part.start + shortest).min(length);
            if part.start < shortest {
                part.start = 0.0;
            }
            if length - part.end < shortest {
                part.end = length;
            }
            match parts.last_mut() {
                Some(last) if part.start - last.end < shortest => {
                    last.end = last.end.max(part.end);
                    last.width = last.width.max(part.width);
                }
                _ => parts.push(part),
            }
        }
        parts
    }
}

/// `m` with its end at `target`, at most at the feed `limit`, which every
/// later feed stage keeps. The intent and an earlier cap stay.
fn part_of(m: &Move, target: P3, limit: f64) -> Move {
    let mut part = m.clone();
    part.target = target;
    if let MoveType::Linear { feed_rate } = &mut part.move_type {
        *feed_rate = feed_rate.min(limit);
        part.feed_cap = Some(part.feed_cap.map_or(limit, |cap| cap.min(limit)));
    }
    part
}

/// Split each row of `annotated` at its slot parts and cap the feed of each
/// slot part. The other parts keep the feed of the row as their cap (see the
/// module doc). `None`: no row has a slot part above its feed, and the
/// toolpath stays as it is.
pub(crate) fn cap_slot_rows(
    annotated: &AnnotatedToolpath,
    params: &SlotRowParams<'_>,
) -> Option<Transformed<Unreconciled>> {
    let old = &annotated.toolpath.moves;
    let block = params.block_scan();
    let mut earlier: Vec<Row> = Vec::new();
    let mut moves: Vec<Move> = Vec::with_capacity(old.len());
    let mut old_to_new = Vec::with_capacity(old.len());
    let mut from: Option<P3> = None;
    let mut changed = false;
    for m in old {
        let first = moves.len();
        let start = from.replace(m.target);
        let row = start.and_then(|a| {
            let feed = m.move_type.feed_rate()?;
            Some((a, feed, params.rows.row(a, m)?))
        });
        if let Some((a, feed, row)) = row {
            let forward = params.rows.scan(a).1 < params.rows.scan(m.target).1;
            let length = row.hi - row.lo;
            let mut at = 0.0;
            for part in params.slot_parts(&row, forward, &earlier, &block) {
                let slot = (params.feed_at_width)(part.width);
                if feed <= slot {
                    continue;
                }
                changed = true;
                let point = |s: f64| {
                    let p = a + (m.target - a) * (s / length);
                    P3::new(p.x, p.y, m.target.z)
                };
                if part.start > at {
                    moves.push(part_of(m, point(part.start), feed));
                }
                let end = if part.end >= length {
                    m.target
                } else {
                    point(part.end)
                };
                moves.push(part_of(m, end, slot));
                at = part.end;
            }
            if at == 0.0 {
                moves.push(m.clone());
            } else if at < length {
                moves.push(part_of(m, m.target, feed));
            }
            let place = earlier.partition_point(|e| e.perp <= row.perp);
            earlier.insert(place, row);
        } else {
            moves.push(m.clone());
        }
        old_to_new.push(Some(first..moves.len()));
    }
    changed.then(|| {
        let remap = MoveRemap { old_to_new };
        let split = AnnotatedToolpath {
            spans: remap.remap_spans(&annotated.spans, moves.len()),
            toolpath: Toolpath { moves },
            spans_valid: annotated.spans_valid,
            produced: annotated.produced.clone(),
        };
        Transformed::from_remap(split, remap)
    })
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;
    use crate::dressup::without_provenance;
    use crate::trace::toolpath_spans::{Span, SpanKind};

    const STEPOVER: f64 = 2.0;
    const RADIUS: f64 = 3.0;
    const SHORTEST: f64 = 0.5;
    /// The depth of the row under test (mm).
    const Z: f64 = -1.0;

    /// The op feed 1000 at the stepover, and 600 at the full width.
    fn feed_at_width(width: f64) -> f64 {
        1200.0 - 100.0 * width
    }

    /// A row in the scan frame: across, start, end, depth.
    type Line = (f64, f64, f64, f64);

    fn block() -> BoundingBox3 {
        BoundingBox3 {
            min: P3::new(-100.0, -100.0, -10.0),
            max: P3::new(100.0, 100.0, 0.0),
        }
    }

    /// The capped parts `(start, end, feed)` of the last of `lines`, along
    /// the scan. Each claim on the split itself is here.
    fn last_row(lines: &[Line], angle_deg: f64, block: BoundingBox3) -> Vec<(f64, f64, f64)> {
        let (sin, cos) = angle_deg.to_radians().sin_cos();
        let at = |perp: f64, s: f64, z: f64| P3::new(s * cos - perp * sin, s * sin + perp * cos, z);
        let mut toolpath = Toolpath::new();
        for &(perp, start, end, z) in lines {
            toolpath.rapid_to(at(perp, start, 5.0));
            toolpath.feed_to_with_intent(at(perp, start, z), 300.0, MoveIntent::EntryPlunge);
            toolpath.feed_to_with_intent(at(perp, end, z), 1000.0, MoveIntent::ClearingCut);
        }
        let count = toolpath.moves.len();
        let row = Span::new(count - 1, count, SpanKind::Region);
        let before = AnnotatedToolpath::with_spans(toolpath, vec![row]);
        let params = SlotRowParams {
            rows: RasterRows {
                angle_deg,
                stepover_mm: STEPOVER,
            },
            engaged_diameter_mm: 2.0 * RADIUS,
            feed_at_width: &feed_at_width,
            block,
            print_step_mm: 0.001,
            shortest_part_mm: SHORTEST,
        };
        let Some(after) = cap_slot_rows(&before, &params) else {
            return Vec::new();
        };
        let after = without_provenance(after);
        after.check_invariants().expect("the spans are valid");
        let moves = &after.toolpath.moves;
        let row = &after.spans[0];
        assert_eq!(row.end_move, moves.len(), "the span holds each part");

        let (perp, start, end, z) = lines[lines.len() - 1];
        let mut from = start;
        let mut capped = Vec::new();
        for m in &moves[row.start_move..row.end_move] {
            assert_eq!(m.intent, MoveIntent::ClearingCut);
            let to = m.target.x * cos + m.target.y * sin;
            assert!((m.target - at(perp, to, z)).norm() < 1e-9, "off the row");
            assert!(
                (to - from) * (end - start).signum() > SHORTEST - 1e-9,
                "a short part or a part in the other direction: {from} to {to}"
            );
            let feed = m.move_type.feed_rate().expect("a fed part");
            // A row with no slot part has no cap. Each part of a split row
            // has its feed as the cap.
            let whole = row.end_move - row.start_move == 1 && feed == 1000.0;
            assert_eq!(m.feed_cap, (!whole).then_some(feed), "from {from} to {to}");
            if feed < 1000.0 {
                capped.push((from, to, feed));
            } else {
                assert_eq!(feed, 1000.0, "the feed of the row");
            }
            from = to;
        }
        assert!((from - end).abs() < 1e-9, "the row ends at its end");
        capped
    }

    fn assert_parts(name: &str, got: &[(f64, f64, f64)], want: &[(f64, f64, f64)]) {
        assert_eq!(got.len(), want.len(), "{name}: {got:?}, not {want:?}");
        for (g, w) in got.iter().zip(want) {
            assert!(
                (g.0 - w.0).abs() < 1e-9 && (g.1 - w.1).abs() < 1e-9 && (g.2 - w.2).abs() < 1e-6,
                "{name}: {got:?}, not {want:?}"
            );
        }
    }

    /// Each case holds on both sides of the row, in both directions, and at
    /// each angle. The row under test runs from 0 to 40.
    #[test]
    fn the_width_comes_from_the_rows_before_it_g_zigzagslot() {
        let ahead = RADIUS - (RADIUS * RADIUS - STEPOVER * STEPOVER).sqrt();
        let noise = 0.5 * LATTICE_EPS * STEPOVER;
        type Case<'a> = (&'a str, &'a [Line], &'a [(f64, f64, f64)]);
        let cases: [Case<'_>; 15] = [
            ("the first row", &[], &[(0.0, 40.0, 600.0)]),
            ("one stepover beside", &[(-2.0, 40.0, 0.0, Z)], &[]),
            ("float noise", &[(-2.0 - noise, 40.0, 0.0, Z)], &[]),
            ("a last row that is nearer", &[(-0.7, 40.0, 0.0, Z)], &[]),
            (
                "a row two stepovers beside",
                &[(-4.0, 0.0, 40.0, Z)],
                &[(0.0, 40.0, 800.0)],
            ),
            (
                "a row past the tool",
                &[(-7.0, 0.0, 40.0, Z)],
                &[(0.0, 40.0, 600.0)],
            ),
            ("a deeper row", &[(-2.0, 0.0, 40.0, Z - 1.0)], &[]),
            (
                "a higher row",
                &[(-2.0, 0.0, 40.0, Z + 0.5)],
                &[(0.0, 40.0, 600.0)],
            ),
            (
                "a shorter row",
                &[(-2.0, 30.0, 5.0, Z)],
                &[(0.0, 5.0, 600.0), (30.0 - ahead, 40.0, 600.0)],
            ),
            (
                "two rows that each cover a part",
                &[(-2.0, 0.0, 10.0, Z), (2.0, 40.0, 20.0, Z)],
                &[(10.0 - ahead, 20.0, 600.0)],
            ),
            (
                "two rows that cover the row together",
                &[(-2.0, 0.0, 22.0, Z), (2.0, 40.0, 20.0, Z)],
                &[],
            ),
            (
                "a long far row and a short near row",
                &[(-4.0, 0.0, 40.0, Z), (-2.0, 30.0, 0.0, Z)],
                &[(30.0 - ahead, 40.0, 800.0)],
            ),
            (
                "a gap below the print step",
                &[(-2.0, 0.0, 20.0, Z), (2.0, 20.0005, 40.0, Z)],
                &[],
            ),
            (
                "a part below the shortest length",
                &[(-2.0, 0.2, 40.0, Z)],
                &[(0.0, SHORTEST, 600.0)],
            ),
            (
                "a fast part below the shortest length",
                &[(-2.0, 10.0, 11.0, Z)],
                &[(0.0, 40.0, 600.0)],
            ),
        ];
        for (name, before, want) in cases {
            for (side, way, angle) in [
                (1.0, 1.0, 0.0),
                (-1.0, 1.0, 0.0),
                (1.0, -1.0, 0.0),
                (-1.0, -1.0, 90.0),
                (1.0, 1.0, 30.0),
                (-1.0, -1.0, 30.0),
            ] {
                let lines: Vec<Line> = before
                    .iter()
                    .copied()
                    .chain([(0.0, 0.0, 40.0, Z)])
                    .map(|(perp, a, b, z)| (side * perp, way * a, way * b, z))
                    .collect();
                let want: Vec<(f64, f64, f64)> = want
                    .iter()
                    .map(|&(a, b, f)| (way * a, way * b, f))
                    .collect();
                let name = format!("{name}, side {side}, way {way}, {angle} degrees");
                assert_parts(&name, &last_row(&lines, angle, block()), &want);
            }
        }
    }

    /// The Face law: a row whose axis is `e` outside the block cuts
    /// `r - e`. The block ends along the row too.
    #[test]
    fn the_block_bounds_the_width_g_zigzagslot() {
        let block = BoundingBox3 {
            min: P3::new(0.0, 0.0, -10.0),
            max: P3::new(50.0, 50.0, 0.0),
        };
        let row = |perp: f64, z: f64| [(perp, -10.0, 60.0, z)];
        // One radius before the block, and the lead that each part has.
        let ahead = RADIUS - (RADIUS * RADIUS - STEPOVER * STEPOVER).sqrt();
        let on_block = |feed: f64| [(-RADIUS - ahead, 50.0, feed)];
        assert_parts(
            "inside",
            &last_row(&row(1.0, Z), 0.0, block),
            &on_block(600.0),
        );
        assert_parts(
            "0.5 mm outside",
            &last_row(&row(-0.5, Z), 0.0, block),
            &on_block(950.0),
        );
        assert_parts("one stepover", &last_row(&row(-1.0, Z), 0.0, block), &[]);
        assert_parts("beside", &last_row(&row(-4.0, Z), 0.0, block), &[]);
        assert_parts("above", &last_row(&row(1.0, 0.0), 0.0, block), &[]);
        // Below the block the board can stand.
        assert_parts(
            "in the board",
            &last_row(&row(-4.0, -11.0), 0.0, block),
            &[(-10.0, 60.0, 600.0)],
        );
    }

    /// A wrong angle finds no row. The count shows it.
    #[test]
    fn a_wrong_angle_finds_no_row_g_zigzagslot() {
        let (sin, cos) = 30.0_f64.to_radians().sin_cos();
        let at = |perp: f64, s: f64, z: f64| P3::new(s * cos - perp * sin, s * sin + perp * cos, z);
        let mut toolpath = Toolpath::new();
        for perp in [0.0, STEPOVER] {
            toolpath.rapid_to(at(perp, 0.0, 5.0));
            toolpath.feed_to_with_intent(at(perp, 0.0, Z), 300.0, MoveIntent::EntryPlunge);
            toolpath.feed_to_with_intent(at(perp, 40.0, Z), 1000.0, MoveIntent::ClearingCut);
        }
        for (angle_deg, rows) in [(30.0, 2), (0.0, 0), (-30.0, 0), (60.0, 0), (120.0, 0)] {
            let raster = RasterRows {
                angle_deg,
                stepover_mm: STEPOVER,
            };
            let want = RowCount {
                level_cuts: 2,
                rows,
            };
            assert_eq!(raster.count_rows(&toolpath), want, "{angle_deg} degrees");
        }
    }
}
