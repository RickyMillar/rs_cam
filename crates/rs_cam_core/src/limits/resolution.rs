//! **The one "not calculated at this resolution" rule** (operator ruling
//! 2026-11-25: no adaptive fine windows; a check that cannot measure a
//! feature at the simulation cell of the job says so plainly).
//!
//! One text shape, written by one function ([`note_text`]):
//!
//! ```text
//! <measure>: <effect>[ on N of M samples]: the <feature> (<w> mm) is too
//! narrow for the <c> mm cell[, so <consequence>]; needs a cell of <n> mm or less
//! ```
//!
//! The effect word is true for the check that writes it ([`Effect`]):
//! "not calculated" where the check leaves the samples out (the groove
//! reading, and the engagement-derived metrics that `sim_measurability`
//! marks not measurable), "not resolved" where the row still counts them.
//!
//! Two thresholds, each derived from how the dexel stock measures:
//!
//! - [`width_max_cell_mm`]: the radial width, the engagement arc, the chip
//!   from that arc and the groove class (`tool_load::rubbing::slot_class`).
//! - [`depth_max_cell_mm`]: the engaged depth (`axial_engagement_mm`, the
//!   engaged span of `dexel_stock::stamping::EngagedSpan`).
//!
//! The note is text in the row detail. It changes no state and never gates
//! an export.

use crate::tool::MillingCutter;

/// What a check could not measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    /// The groove reading of the rubbing row: the both-sides class and the
    /// ratio depth / top width.
    GrooveRatio,
    /// The radial width of a sample, the engagement arc from it, and every
    /// number that reads the arc: the peak chip, the power, the deflection
    /// and the force-budget width.
    EngagementWidth,
    /// The engaged depth of a sample.
    EngagedDepth,
}

/// What the check does with a measure it cannot resolve. The word of the
/// note follows it, so the note never says "not calculated" over a number
/// that the row still prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The check leaves the samples out: "not calculated".
    NotCalculated,
    /// The row still counts the samples: "not resolved", and the note says
    /// that the row counts them.
    StillCounted,
    /// The value reads low by a bound: "not resolved", and the note states
    /// the bound.
    ReadsLow,
}

impl Measure {
    /// What the check does with this measure when the cell cannot resolve
    /// it.
    #[must_use]
    pub const fn effect(self) -> Effect {
        match self {
            // `tool_load::rubbing::groove_of` leaves a `NotResolved` sample
            // out of the groove numbers.
            Self::GrooveRatio => Effect::NotCalculated,
            // The chip, power, deflection and depth gates still judge the
            // sample (changing that would change an export state).
            Self::EngagementWidth => Effect::StillCounted,
            Self::EngagedDepth => Effect::ReadsLow,
        }
    }

    /// The name of the measure at the start of the note.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::GrooveRatio => "Groove depth/width",
            Self::EngagementWidth => "Engagement width, arc and chip",
            Self::EngagedDepth => "Engaged depth",
        }
    }

    /// The feature that is too narrow.
    #[must_use]
    pub const fn feature(self) -> &'static str {
        match self {
            Self::GrooveRatio => "groove",
            Self::EngagementWidth => "engaged width",
            // The width of the profile one cell above its point
            // (`depth_note`).
            Self::EngagedDepth => "tip",
        }
    }
}

/// One measure that the cell cannot resolve.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NotResolved {
    /// What was not measured.
    pub measure: Measure,
    /// The width of the feature (mm). For a sample population: the
    /// narrowest feature.
    pub feature_mm: f64,
    /// The simulation cell (mm).
    pub cell_mm: f64,
    /// The largest cell that resolves the feature (mm); `None` when no
    /// cell resolves it.
    pub needs_cell_mm: Option<f64>,
    /// `(not resolved, of)` samples, for a sample population.
    pub samples: Option<(usize, usize)>,
    /// The largest error of the value (mm), for [`Effect::ReadsLow`].
    pub error_mm: Option<f64>,
}

impl NotResolved {
    /// THE text of the note ([`note_text`]).
    #[must_use]
    pub fn text(&self) -> String {
        let effect = self.measure.effect();
        let scope = match self.samples {
            Some((n, of)) => format!(" on {n} of {of} samples"),
            None => String::new(),
        };
        let effect_words = match effect {
            Effect::NotCalculated => format!("not calculated{scope}"),
            Effect::StillCounted => format!("not resolved{scope}, and the row still counts them"),
            Effect::ReadsLow => format!("not resolved{scope}"),
        };
        let consequence = match (effect, self.error_mm) {
            (Effect::ReadsLow, Some(e)) => Some(format!("so it can read up to {e:.2} mm low")),
            (Effect::ReadsLow | Effect::NotCalculated | Effect::StillCounted, _) => None,
        };
        // The stated cell rounds DOWN to 0.01 mm, so a cell of the stated
        // size resolves the feature.
        let needs = match self.needs_cell_mm {
            Some(c) if (c * 100.0).floor() >= 1.0 => format!(
                "needs a cell of {:.2} mm or less",
                (c * 100.0).floor() / 100.0
            ),
            Some(_) => "needs a cell under 0.01 mm".to_owned(),
            None => match effect {
                Effect::ReadsLow => {
                    "no cell holds it to one cell; a finer cell lowers it in proportion".to_owned()
                }
                Effect::NotCalculated | Effect::StillCounted => {
                    "no cell size resolves it".to_owned()
                }
            },
        };
        note_text(
            self.measure.name(),
            &effect_words,
            &format!("the {} ({:.2} mm)", self.measure.feature(), self.feature_mm),
            Some(self.cell_mm),
            consequence.as_deref(),
            &needs,
        )
    }
}

/// **THE one writer of the shape** (see the module docs). Every note of a
/// measure below the resolving power of the cell goes through it: the rows
/// ([`NotResolved::text`]) and the measurability report
/// (`stock::sim_measurability::MeasurabilityReason::describe`).
#[must_use]
pub fn note_text(
    measure: &str,
    effect: &str,
    feature: &str,
    cell_mm: Option<f64>,
    consequence: Option<&str>,
    needs: &str,
) -> String {
    let cell = match cell_mm {
        Some(c) => format!("the {c:.2} mm cell"),
        None => "the simulation cell".to_owned(),
    };
    let consequence = consequence.map_or(String::new(), |c| format!(", {c}"));
    format!("{measure}: {effect}: {feature} is too narrow for {cell}{consequence}; {needs}")
}

/// The measures of one cut group that the cell cannot resolve. The rows of
/// the gates add the note text to their detail (`limits::rows_of_verdict`).
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GroupResolution {
    /// The engaged width of the group's samples ([`Measure::EngagementWidth`]).
    pub width: Option<NotResolved>,
    /// The engaged depth of the tool ([`Measure::EngagedDepth`]).
    pub depth: Option<NotResolved>,
}

impl GroupResolution {
    /// The note texts of the measures that a row of `measures` reads.
    #[must_use]
    pub fn texts(&self, measures: &[Measure]) -> Vec<String> {
        let mut out = Vec::new();
        for m in measures {
            let note = match m {
                Measure::EngagementWidth => self.width,
                Measure::EngagedDepth => self.depth,
                // The rubbing row writes its groove note itself
                // (`GrooveReading::not_resolved_note`).
                Measure::GrooveRatio => None,
            };
            out.extend(note.map(|n| n.text()));
        }
        out
    }
}

/// **The largest cell (mm) that resolves a radial width of `width_mm`.**
///
/// Derivation (`tool_load::rubbing::full_slot_radial_shortfall`): a cell
/// enters the width only at coverage 0.95 (`PERP_COVERAGE_GATE`), so each
/// side of the width loses at most `c sqrt(2)`, and a full width reads short
/// by at most `2 sqrt(2) c`. When that shortfall reaches one half of the
/// width, a full slot and a half immersion read the same, and so do the arcs
/// `pi` and `pi / 2` that the simulation derives from them. So the width is
/// resolved only when `2 sqrt(2) c / w < 1/2`, that is `c < w / (4 sqrt(2))`.
#[must_use]
pub fn width_max_cell_mm(width_mm: f64) -> f64 {
    width_mm / (4.0 * std::f64::consts::SQRT_2)
}

/// True when the cell `cell_mm` resolves a radial width of `width_mm`
/// ([`width_max_cell_mm`], strict). False for a cell or a width that is not
/// a positive number.
#[must_use]
pub fn width_resolved(cell_mm: f64, width_mm: f64) -> bool {
    cell_mm.is_finite()
        && cell_mm > 0.0
        && width_mm.is_finite()
        && width_mm > 0.0
        && cell_mm < width_max_cell_mm(width_mm)
}

/// The note of a sample population whose engaged widths are `widths_mm`
/// (one per sample that has a width), at the cell `cell_mm`. `None` when
/// every width is resolved, or when the cell is not stated.
#[must_use]
pub fn width_note(
    measure: Measure,
    widths_mm: impl IntoIterator<Item = f64>,
    cell_mm: Option<f64>,
) -> Option<NotResolved> {
    let cell_mm = cell_mm.filter(|c| c.is_finite() && *c > 0.0)?;
    let mut of = 0usize;
    let mut not_resolved = 0usize;
    let mut narrowest = f64::INFINITY;
    for w in widths_mm {
        if !(w.is_finite() && w > 0.0) {
            continue;
        }
        of += 1;
        if !width_resolved(cell_mm, w) {
            not_resolved += 1;
            narrowest = narrowest.min(w);
        }
    }
    (not_resolved > 0).then(|| NotResolved {
        measure,
        feature_mm: narrowest,
        cell_mm,
        needs_cell_mm: Some(width_max_cell_mm(narrowest)),
        samples: Some((not_resolved, of)),
        error_mm: None,
    })
}

/// The profile height of `tool` at the half diagonal of the cell `c`, minus
/// the cell: the depth rule holds where this is at or below zero. `None`
/// past the radius of the profile.
fn depth_shortfall(tool: &dyn MillingCutter, c: f64) -> Option<f64> {
    tool.height_at_radius(c * std::f64::consts::FRAC_1_SQRT_2)
        .map(|h| h - c)
}

/// **The largest cell (mm) at which the engaged depth of `tool` is exact to
/// one cell.** `None` when no cell is.
///
/// Derivation (G-VDEPTH, `dexel_stock::stamping::EngagedSpan`): the depth is
/// the highest material top over a cut cell minus the lowest cutter surface
/// over a cut cell. The top is read at its own cell with no lateral error.
/// The low point is the surface over the cut cell nearest to the tool axis,
/// whose centre is at most half a cell diagonal, `c / sqrt(2)`, from the
/// axis. There the surface is `h(c / sqrt(2))` above the tip (`h` = the
/// profile height, `MillingCutter::height_at_radius`, the profile the
/// simulation stamps). So the depth reads up to `h(c / sqrt(2))` low. The
/// depth is resolved when that error is at most one cell:
/// `h(c / sqrt(2)) <= c`.
///
/// - A flat end mill: `h = 0`, every cell.
/// - A ball of radius `R`: `h ~ c^2 / (4 R)`, every cell up to about `4 R`.
/// - A pointed V of half angle `a`: `h = c / (sqrt(2) tan a)`, so every cell
///   when `tan a >= 1 / sqrt(2)` (a >= 35.26 degrees) and no cell below it.
///
/// The search scans `c` up to `sqrt(2) R` (where the half diagonal reaches
/// the radius) and keeps the largest `c` below which every scanned cell
/// holds; a bisection then refines the first failure.
#[must_use]
pub fn depth_max_cell_mm(tool: &dyn MillingCutter) -> Option<f64> {
    let r = tool.radius();
    if !(r.is_finite() && r > 0.0) {
        return None;
    }
    let cap = r * std::f64::consts::SQRT_2;
    const STEPS: usize = 1000;
    let step = cap / STEPS as f64;
    let holds = |c: f64| depth_shortfall(tool, c).is_some_and(|s| s <= 0.0);
    let mut good: Option<f64> = None;
    for k in 1..=STEPS {
        let c = step * k as f64;
        if holds(c) {
            good = Some(c);
            continue;
        }
        let lo = good?;
        let (mut lo, mut hi) = (lo, c);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if holds(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        return Some(lo);
    }
    good
}

/// The engaged-depth note of `tool` at the cell `cell_mm`: `None` when the
/// cell resolves the depth ([`depth_max_cell_mm`]) or is not stated. The
/// feature width is the width of the profile one cell above its point; the
/// error is the bound `h(c / sqrt(2))` of [`depth_max_cell_mm`].
#[must_use]
pub fn depth_note(tool: &dyn MillingCutter, cell_mm: Option<f64>) -> Option<NotResolved> {
    let cell_mm = cell_mm.filter(|c| c.is_finite() && *c > 0.0)?;
    let needs = depth_max_cell_mm(tool);
    if needs.is_some_and(|n| cell_mm <= n) {
        return None;
    }
    Some(NotResolved {
        measure: Measure::EngagedDepth,
        feature_mm: 2.0 * tool.width_at_height(cell_mm),
        cell_mm,
        needs_cell_mm: needs,
        samples: None,
        error_mm: tool.height_at_radius(cell_mm * std::f64::consts::FRAC_1_SQRT_2),
    })
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::unwrap_used,
        reason = "test: a panic is how a test reports a failure"
    )]

    use super::*;
    use crate::tool::{BallEndmill, FlatEndmill, VBitEndmill};

    #[test]
    fn the_width_rule_is_the_half_shortfall_line() {
        // `2 sqrt(2) c / w = 1/2` at the threshold.
        let w = 1.1;
        let c = width_max_cell_mm(w);
        assert!((2.0 * std::f64::consts::SQRT_2 * c / w - 0.5).abs() < 1e-12);
        assert!(!width_resolved(c, w));
        assert!(width_resolved(c * 0.999, w));
    }

    #[test]
    fn the_note_has_the_one_text_shape() {
        let note = width_note(Measure::GrooveRatio, [1.1, 5.0, 0.9], Some(0.2)).unwrap();
        assert_eq!(
            note.text(),
            "Groove depth/width: not calculated on 2 of 3 samples: the groove (0.90 mm) is \
             too narrow for the 0.20 mm cell; needs a cell of 0.15 mm or less"
        );
        let width = width_note(Measure::EngagementWidth, [0.9], Some(0.2)).unwrap();
        assert_eq!(
            width.text(),
            "Engagement width, arc and chip: not resolved on 1 of 1 samples, and the row \
             still counts them: the engaged width (0.90 mm) is too narrow for the 0.20 mm \
             cell; needs a cell of 0.15 mm or less"
        );
        assert!(width_note(Measure::GrooveRatio, [5.0], Some(0.2)).is_none());
        assert!(width_note(Measure::GrooveRatio, [0.5], None).is_none());
    }

    #[test]
    fn the_depth_rule_follows_the_profile() {
        // A flat end mill: every cell up to the scan cap.
        let flat = FlatEndmill::new(6.0, 20.0);
        let n = depth_max_cell_mm(&flat).unwrap();
        assert!((n - 3.0 * std::f64::consts::SQRT_2).abs() < 1e-9);
        assert!(depth_note(&flat, Some(0.2)).is_none());
        // A ball: resolved at a normal cell.
        assert!(depth_note(&BallEndmill::new(6.0, 20.0), Some(0.2)).is_none());
        // A pointed 20 degree V: no cell (tan 10 deg < 1 / sqrt 2).
        let v20 = VBitEndmill::new(3.175, 20.0, 0.0, 12.0).unwrap();
        assert!(depth_max_cell_mm(&v20).is_none());
        let note = depth_note(&v20, Some(0.2)).unwrap();
        assert!(
            note.text()
                .ends_with("a finer cell lowers it in proportion")
                && note.text().contains("so it can read up to 0.80 mm low"),
            "{}",
            note.text()
        );
        // A pointed 90 degree V: every cell (tan 45 deg >= 1 / sqrt 2).
        let v90 = VBitEndmill::new(6.0, 90.0, 0.0, 12.0).unwrap();
        assert!(depth_note(&v90, Some(0.2)).is_none());
    }
}
