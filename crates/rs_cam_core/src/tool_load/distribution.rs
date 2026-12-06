//! **Cut-metric distributions: the gate's own population, binned.**
//! Package B of `planning/sim_cut_metrics_2026-09-23/PLAN.md` (§3.1, §4 B).
//!
//! A gate verdict states one number: the peak (or the median) against a
//! bound. The operator's first question is different: "how much of the cut
//! is outside the limit?" This module answers it with a histogram of the
//! SAME samples the gate judged, weighted by cutting time.
//!
//! ## The population is the gate's population
//!
//! If the histogram and the gate read different samples, the card shows
//! mass outside the band while the badge says `Within` (§5). So each
//! population below calls the gate's own filters and per-sample functions.
//! It does not copy them:
//!
//! | Metric | Filters and per-sample value |
//! |---|---|
//! | Chipload | the headline group's removing samples (every sample that removes material, at any feed, P29-6 6b, 6d), the validity test [`super::chipload::has_chip_number`] (a chip model, not air class), [`super::display::peak_chip_per_tooth`] (P11b2: the peak chip) |
//! | Power | [`super::power::sample_power_kw`] at [`super::effective_feed_for_sample`], over the headline group |
//! | Deflection | [`super::deflection::sample_tip_deflection_mm`] at [`super::deflection::deflection_feed_per_tooth_mm`], over the headline group |
//! | Depth of cut | the headline group, then the depth gate's `depth_number` (a sample with a number: P29-6 6c); the value is `axial_engagement_mm` |
//! | Engagement | no gate; the power gate's pre-filter (cutting, not air, arc captured), over the headline group; the value is the arc in degrees |
//! | Cut force (P17) | [`super::cut_force::cut_points`] (the deflection gate's filters, [`super::deflection::sample_engagement`], the headline group); the value is `force_n`, [`super::cut_force::sample_peak_force_n`]; the ceiling is [`super::cut_force::budget_line`] (lead ruling 3) |
//!
//! The sentry `tests/histogram_population_is_the_gate_population_g_cuthist.rs`
//! holds this: the population maximum equals the gate's `display_peak`, and
//! the population size equals the gate's `population.contributing`.
//!
//! ## The bounds are the gate's bounds
//!
//! The histogram reads its bounds from the verdict
//! ([`CriterionStatus::bound`] and [`CriterionStatus::bound_source`]). It
//! adds no bound. The chipload floor is present only when the vendor row
//! publishes one ([`BoundSource::VendorChipBand`] `floor_mm_per_tooth`).
//! Engagement has no bound. The cut force has the machine force budget as
//! its ceiling only under the `ForceBudget` depth-cap rule; its state is
//! then `Within` or `Exceeds` by [`super::boundary::exceeds_high`] at zero
//! tolerance, and `None` (a reading, no verdict) without the line. Its
//! bound source is [`BoundSource::MachineForceBudget`] of the peak sample,
//! which does not gate an export, so the card is advisory.
//!
//! The in-band and out-of-band shares use the gate's boundary contract
//! ([`super::boundary::exceeds_high`], [`super::boundary::below_low`]) at
//! zero tolerance. The gate verdict stays the authority on the state: a
//! non-zero `above_s` beside a `Within` verdict is possible when a caller
//! widened the trigger through [`super::ToleranceBands`].
//!
//! ## The weight
//!
//! Each sample carries its `segment_time_s`. The Y axis is the share of
//! cutting time (§7 answer 2), because a sample count over-weights short,
//! dense moves.
//!
//! ## What returns what
//!
//! - A criterion that does not apply to the operation
//!   ([`UnmodeledReason::NotApplicableForOp`]), and every kind this module
//!   does not bin (gantry push, the drill trio), returns `None`: no card.
//! - A criterion that is `Unmodeled` for another reason returns
//!   [`NotMeasuredReason::Unmodeled`] with the gate's reason.
//! - A criterion whose population is empty returns
//!   [`NotMeasuredReason::Vacuous`] (X-VAC). It never returns an empty
//!   histogram.

use serde::{Deserialize, Serialize};

use crate::stock::simulation_cut::SimulationCutTrace;

use super::verdict::{
    BoundSource, CriterionKind, CriterionStatus, GatePopulation, LoadState, PopulationUnit,
    ToolpathLoadVerdict, UnmodeledReason,
};
use super::{GateEnv, ToolpathLoadContext};

/// The number of inner bins a card draws. The two overflow bins come in
/// addition to these.
pub const DEFAULT_BIN_COUNT: usize = 24;

/// The lower percentile of the inner range. Values below it go to the
/// underflow bin, so one spike does not squash the other bins.
pub const RANGE_PERCENTILE_LOW: f64 = 0.005;

/// The upper percentile of the inner range. Values above it go to the
/// overflow bin.
pub const RANGE_PERCENTILE_HIGH: f64 = 0.995;

/// The quantity a distribution bins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "criterion")]
pub enum DistributionMetric {
    /// A gate quantity, in the gate's own unit ([`CriterionKind::unit`]).
    /// Only `Chipload`, `Power`, `Deflection` and `DepthOfCut` bin.
    Criterion(CriterionKind),
    /// The engagement arc, in degrees. No gate judges it, so it has no
    /// bound and no verdict.
    Engagement,
    /// P17: the peak engaged-edge force of each sample, in newtons
    /// (`super::cut_force`). The machine force budget is its ceiling only
    /// under the `ForceBudget` depth-cap rule (lead ruling 3).
    CutForce,
}

impl DistributionMetric {
    /// The unit of the binned values. For a criterion this is the gate's
    /// unit, so the histogram and the bound use one unit. Deflection is in
    /// millimetres here; a surface that shows micrometres converts both.
    #[must_use]
    pub fn unit(self) -> &'static str {
        match self {
            DistributionMetric::Criterion(kind) => kind.unit(),
            DistributionMetric::Engagement => "deg",
            DistributionMetric::CutForce => "N",
        }
    }

    /// The words and the display scale of a chart of the metric (P29-10
    /// 10e: the one writer; the viz card, its line and the trace modal read
    /// it). One match, no wildcard.
    #[must_use]
    pub fn text(self) -> MetricText {
        match self {
            DistributionMetric::Criterion(kind) => match kind {
                CriterionKind::Chipload => MetricText {
                    title: "Chipload",
                    unit: "mm/tooth",
                    scale: 1.0,
                    above: "overload",
                },
                CriterionKind::DepthOfCut => MetricText {
                    title: "Depth of cut",
                    unit: "mm",
                    scale: 1.0,
                    above: "flex",
                },
                // The gate bins deflection in millimetres; a chart reads
                // micrometres, and so do its bounds (1 mm = 1000 um).
                CriterionKind::Deflection => MetricText {
                    title: "Tool deflection",
                    unit: "\u{00b5}m",
                    scale: 1000.0,
                    above: "chatter",
                },
                CriterionKind::Power => MetricText {
                    title: "Spindle power",
                    unit: "kW",
                    scale: 1.0,
                    above: "stall",
                },
                CriterionKind::GantryPush
                | CriterionKind::DrillChipWelding
                | CriterionKind::DrillPeckAdequacy
                | CriterionKind::DrillPlungeFeed
                | CriterionKind::RubbingFloor
                | CriterionKind::VendorDepth => MetricText {
                    title: kind.label(),
                    unit: kind.unit(),
                    scale: 1.0,
                    above: "over limit",
                },
            },
            DistributionMetric::Engagement => MetricText {
                title: "Engagement",
                unit: "\u{00b0}",
                scale: 1.0,
                above: "over limit",
            },
            DistributionMetric::CutForce => MetricText {
                title: "Cut force",
                unit: "N",
                scale: 1.0,
                above: "over budget",
            },
        }
    }
}

/// The words and the display scale of a metric chart
/// ([`DistributionMetric::text`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetricText {
    /// The chart title.
    pub title: &'static str,
    /// The display unit. It differs from [`DistributionMetric::unit`] only
    /// for deflection.
    pub unit: &'static str,
    /// Display value = core value x `scale`.
    pub scale: f64,
    /// The one-word consequence of time above the ceiling.
    pub above: &'static str,
}

/// One member of a gate population.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PopulationSample {
    /// The gate's per-sample value, in [`DistributionMetric::unit`].
    pub value: f64,
    /// The sample's `segment_time_s`: its share of cutting time.
    pub weight_s: f64,
    /// The sample's `move_index`, so a surface can seek the playhead.
    pub move_index: usize,
    /// The sample's index into `SimulationCutTrace::samples`.
    pub sample_index: usize,
}

/// **A time-weighted histogram of one population.**
///
/// # Layout
///
/// `edges` has one more entry than each per-bin vector. Bin `i` covers
/// `edges[i]..=edges[i + 1]`.
///
/// - Bin 0 is the underflow bin. It holds the values below the inner
///   range. Its lower edge is the population minimum.
/// - The last bin is the overflow bin. It holds the values above the
///   inner range. Its upper edge is the population maximum.
/// - The inner bins between them divide the inner range into equal
///   widths. The inner range is the 0.5 to 99.5 percentile of the
///   population. It does not widen to include a bound: a bound far from
///   the data would squash every bar into a few bins. `floor` and
///   `ceiling` carry the bounds, and a surface that draws one outside the
///   inner range marks it at the chart edge.
///
/// An overflow bin can have zero width and zero weight. Its width is not
/// to scale with the inner bins: draw it as a fixed stub, so a spike is
/// never hidden and never stretches the axis.
///
/// # Shares
///
/// `below_s + above_s + in_band_s == total_s`, and the sum of `weights_s`
/// is `total_s`. Values that are not finite are left out of every sum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Histogram {
    /// Bin edges, ascending and finite.
    pub edges: Vec<f64>,
    /// Cutting time (s) in each bin.
    pub weights_s: Vec<f64>,
    /// Samples in each bin.
    pub counts: Vec<usize>,
    /// The `move_index` of the first sample (in trace order) in each bin.
    /// `None` for an empty bin.
    pub first_move_per_bin: Vec<Option<usize>>,
    /// The lower bound the gate has, if any. The chipload floor only.
    pub floor: Option<f64>,
    /// The upper bound the gate has, if any.
    pub ceiling: Option<f64>,
    /// Cutting time (s) below `floor`. Zero when there is no floor.
    pub below_s: f64,
    /// Cutting time (s) above `ceiling`. Zero when there is no ceiling.
    pub above_s: f64,
    /// Cutting time (s) inside the bounds, counted on its own path.
    pub in_band_s: f64,
    /// Cutting time (s) of every finite value.
    pub total_s: f64,
}

impl Histogram {
    /// Bin `samples` into `bin_count` inner bins plus two overflow bins.
    ///
    /// `floor` and `ceiling` are the gate's bounds. Pass `None` for a bound
    /// the gate does not have; this function never makes one up. A
    /// `bin_count` of zero is read as one.
    #[must_use]
    pub fn build(
        samples: &[PopulationSample],
        floor: Option<f64>,
        ceiling: Option<f64>,
        bin_count: usize,
    ) -> Self {
        let inner_bins = bin_count.max(1);
        let mut values: Vec<f64> = samples
            .iter()
            .map(|s| s.value)
            .filter(|v| v.is_finite())
            .collect();
        values.sort_by(f64::total_cmp);

        let bounds = [floor, ceiling];
        let finite_bounds = || bounds.iter().flatten().copied().filter(|b| b.is_finite());
        let (pop_min, pop_max) = match (values.first(), values.last()) {
            (Some(&lo), Some(&hi)) => (lo, hi),
            _ => {
                // No finite value. The range comes from the bounds alone,
                // or is the unit interval when there is no bound.
                let lo = finite_bounds().fold(f64::INFINITY, f64::min);
                let hi = finite_bounds().fold(f64::NEG_INFINITY, f64::max);
                if lo.is_finite() && hi.is_finite() {
                    (lo, hi)
                } else {
                    (0.0, 1.0)
                }
            }
        };
        // The inner range follows the data only. The shares below come
        // from the exact values against the bounds, so a bound outside the
        // range still sorts every sample.
        let mut lo = percentile(&values, RANGE_PERCENTILE_LOW).unwrap_or(pop_min);
        let mut hi = percentile(&values, RANGE_PERCENTILE_HIGH).unwrap_or(pop_max);
        if hi <= lo {
            // Every value is equal and no bound is apart from it. Give the
            // inner range a width so the bins do not divide by zero. This
            // is a display range, not a bound.
            let pad = if lo.abs() > 0.0 {
                lo.abs() * 0.05
            } else {
                1e-6
            };
            lo -= pad;
            hi += pad;
        }

        let inner_width = (hi - lo) / inner_bins as f64;
        let mut edges = Vec::with_capacity(inner_bins + 3);
        edges.push(pop_min.min(lo));
        for k in 0..=inner_bins {
            edges.push(if k == inner_bins {
                hi
            } else {
                lo + inner_width * k as f64
            });
        }
        edges.push(pop_max.max(hi));

        let bin_total = inner_bins + 2;
        let mut weights_s = vec![0.0; bin_total];
        let mut counts = vec![0_usize; bin_total];
        let mut first_move_per_bin: Vec<Option<usize>> = vec![None; bin_total];
        let (mut below_s, mut above_s, mut in_band_s, mut total_s) = (0.0, 0.0, 0.0, 0.0);

        for s in samples {
            if !s.value.is_finite() {
                continue;
            }
            let bin = if s.value < lo {
                0
            } else if s.value > hi {
                inner_bins + 1
            } else {
                let k = ((s.value - lo) / inner_width).floor();
                // `k` is finite and at least zero here; the cast saturates.
                1 + (k as usize).min(inner_bins - 1)
            };
            if let Some(w) = weights_s.get_mut(bin) {
                *w += s.weight_s;
            }
            if let Some(c) = counts.get_mut(bin) {
                *c += 1;
            }
            if let Some(first) = first_move_per_bin.get_mut(bin)
                && first.is_none()
            {
                *first = Some(s.move_index);
            }
            total_s += s.weight_s;
            if floor.is_some_and(|f| super::boundary::below_low(s.value, f, 0.0)) {
                below_s += s.weight_s;
            } else if ceiling.is_some_and(|c| super::boundary::exceeds_high(s.value, c, 0.0)) {
                above_s += s.weight_s;
            } else {
                in_band_s += s.weight_s;
            }
        }

        Self {
            edges,
            weights_s,
            counts,
            first_move_per_bin,
            floor,
            ceiling,
            below_s,
            above_s,
            in_band_s,
            total_s,
        }
    }

    /// The share of cutting time inside the bounds, from 0 to 1. `None`
    /// when the histogram holds no cutting time.
    #[must_use]
    pub fn in_band_share(&self) -> Option<f64> {
        (self.total_s > 0.0).then(|| self.in_band_s / self.total_s)
    }
}

/// Nearest-rank percentile of an ascending slice. `None` when it is empty.
fn percentile(sorted: &[f64], p: f64) -> Option<f64> {
    let last = sorted.len().checked_sub(1)?;
    let idx = (p.clamp(0.0, 1.0) * last as f64).round() as usize;
    sorted.get(idx.min(last)).copied()
}

/// Why a metric has no histogram, although it applies to the operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "detail")]
pub enum NotMeasuredReason {
    /// The gate did not model the criterion. The reason is the gate's own.
    Unmodeled(UnmodeledReason),
    /// The gate modelled the criterion, but no sample reached its
    /// comparison (X-VAC). Word it with [`GatePopulation::vacuity_clause`].
    Vacuous(GatePopulation),
}

/// A measured distribution and what the gate said beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricDistribution {
    pub metric: DistributionMetric,
    /// The gate verdict. `None` for engagement, which has no gate. The
    /// card colours its headline by this, not by the in-band share.
    pub state: Option<LoadState>,
    /// Where the bounds came from, as the gate states it. `None` when the
    /// histogram has no bound.
    pub bound_source: Option<BoundSource>,
    /// The gate's own population statement. For engagement, the population
    /// this module counted.
    pub population: GatePopulation,
    pub histogram: Histogram,
}

/// The outcome for one metric that applies to the operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "detail")]
pub enum DistributionOutcome {
    Measured(Box<MetricDistribution>),
    NotMeasured(NotMeasuredReason),
}

/// **The one public door.** Bin one metric of one toolpath.
///
/// `verdict` must be the verdict the gates returned for `ctx` and `env`
/// (for example from [`super::evaluate_toolpath`], or a cached copy of it).
/// This function reads the state and the bounds from the verdict, and it
/// reads the population from `env.sim_trace` through the gate's own
/// filters. When `verdict.toolpath_id` is not `ctx.toolpath_id()`, the
/// function returns `None`.
///
/// Returns `None` when the metric has no card for this operation: the
/// criterion is `NotApplicableForOp`, or the kind is one this module does
/// not bin. See the module documentation.
#[must_use]
pub fn metric_distribution(
    metric: DistributionMetric,
    verdict: &ToolpathLoadVerdict,
    ctx: &ToolpathLoadContext<'_>,
    env: &GateEnv<'_>,
) -> Option<DistributionOutcome> {
    if verdict.toolpath_id != ctx.toolpath_id() {
        tracing::warn!(
            verdict_toolpath = verdict.toolpath_id.raw(),
            ctx_toolpath = ctx.toolpath_id().raw(),
            "metric_distribution: the verdict is for a different toolpath"
        );
        return None;
    }
    match metric {
        DistributionMetric::Criterion(kind) => {
            let status = criterion_status(kind, verdict)?;
            // S6: the verdict's gate rows judge the stock population (see
            // `evaluate_toolpath`), so the histogram bins the same one.
            // `None` under the default: every sample is in it.
            let stock_view = env
                .sim_trace
                .and_then(|t| t.stock_population_view(ctx.toolpath_id(), ctx.material()));
            match &stock_view {
                Some(view) => {
                    let view_env = GateEnv {
                        sim_trace: Some(view),
                        ..*env
                    };
                    criterion_distribution(kind, &status, ctx, &view_env)
                }
                None => criterion_distribution(kind, &status, ctx, env),
            }
        }
        DistributionMetric::Engagement => engagement_distribution(ctx, env),
        DistributionMetric::CutForce => {
            // S6: the verdict's `cut_force` reads the stock population
            // (`evaluate_population`), so the histogram bins the same one.
            let stock_view = env
                .sim_trace
                .and_then(|t| t.stock_population_view(ctx.toolpath_id(), ctx.material()));
            match &stock_view {
                Some(view) => {
                    let view_env = GateEnv {
                        sim_trace: Some(view),
                        ..*env
                    };
                    cut_force_distribution(verdict, ctx, &view_env)
                }
                None => cut_force_distribution(verdict, ctx, env),
            }
        }
    }
}

/// P17: the force card. `None` on a drill (no card). The refusals mirror
/// the deflection gate's: no trace, no force line, no arc captured. The
/// population is the verdict's reading when it holds one, else this
/// module's count.
fn cut_force_distribution(
    verdict: &ToolpathLoadVerdict,
    ctx: &ToolpathLoadContext<'_>,
    env: &GateEnv<'_>,
) -> Option<DistributionOutcome> {
    if !super::groups::headline_is_judged(ctx, crate::limits::LimitId::ForceBudget) {
        return None;
    }
    let Some(trace) = env.sim_trace else {
        return Some(DistributionOutcome::NotMeasured(
            NotMeasuredReason::Unmodeled(UnmodeledReason::SimulationRequired),
        ));
    };
    if ctx.material().force_line().is_err() {
        return Some(DistributionOutcome::NotMeasured(
            NotMeasuredReason::Unmodeled(UnmodeledReason::MaterialUnvalidated),
        ));
    }
    // The deflection gate's third refusal: no sample of this toolpath
    // carries an arc, so the force has no engagement to read.
    let any_arc_captured = trace.samples.iter().any(|s| {
        s.toolpath_id == ctx.toolpath_id() && s.is_cutting && s.arc_engagement_radians.is_some()
    });
    if !any_arc_captured {
        return Some(DistributionOutcome::NotMeasured(
            NotMeasuredReason::Unmodeled(UnmodeledReason::ArcEngagementNotCaptured),
        ));
    }
    let samples = gate_population(DistributionMetric::CutForce, ctx, env);
    let population = verdict.cut_force.as_ref().map_or_else(
        || {
            GatePopulation::new(
                samples.len(),
                offered_count(ctx, env),
                PopulationUnit::Samples,
            )
        },
        |reading| reading.population,
    );
    if population.is_vacuous() {
        return Some(DistributionOutcome::NotMeasured(
            NotMeasuredReason::Vacuous(population),
        ));
    }
    if samples.len() != population.contributing {
        tracing::warn!(
            histogram_samples = samples.len(),
            reading_contributing = population.contributing,
            "cut-force histogram population differs from the reading population"
        );
    }
    let budget_n = super::cut_force::budget_line(ctx, env);
    let peak = samples
        .iter()
        .filter(|s| s.value.is_finite())
        .max_by(|a, b| a.value.total_cmp(&b.value));
    // The line and its source exist together (lead ruling 3): the bound
    // source is the budget at the peak sample's width, chip and depth.
    let (state, bound_source) = match (budget_n, peak) {
        (Some(budget), Some(peak)) => {
            let state = if super::boundary::exceeds_high(peak.value, budget, 0.0) {
                LoadState::Exceeds
            } else {
                LoadState::Within
            };
            let sample = trace.samples.get(peak.sample_index);
            let ae_mm = sample
                .and_then(|s| super::deflection::sample_engagement(ctx.tool(), s))
                .map_or(0.0, |e| e.ae_mm());
            let fz_mm = sample.map_or(0.0, |s| {
                super::deflection::deflection_feed_per_tooth_mm(
                    s,
                    ctx.tool(),
                    &trace.predicted_feeds,
                )
            });
            let depth_mm = sample.map_or(0.0, |s| s.axial_engagement_mm);
            (
                Some(state),
                Some(BoundSource::MachineForceBudget {
                    budget_n: budget,
                    ae_mm,
                    fz_mm,
                    depth_mm,
                }),
            )
        }
        (Some(_), None) | (None, _) => (None, None),
    };
    let histogram = Histogram::build(&samples, None, budget_n, DEFAULT_BIN_COUNT);
    Some(DistributionOutcome::Measured(Box::new(
        MetricDistribution {
            metric: DistributionMetric::CutForce,
            state,
            bound_source,
            population,
            histogram,
        },
    )))
}

/// The generic row of the criteria this module bins.
fn criterion_status(
    kind: CriterionKind,
    verdict: &ToolpathLoadVerdict,
) -> Option<CriterionStatus<'_>> {
    match kind {
        CriterionKind::Chipload => Some(verdict.chipload.as_criterion_status()),
        CriterionKind::Power => Some(verdict.power.as_criterion_status()),
        CriterionKind::Deflection => Some(verdict.deflection.as_criterion_status()),
        CriterionKind::DepthOfCut => Some(verdict.depth.as_criterion_status()),
        CriterionKind::GantryPush
        | CriterionKind::DrillChipWelding
        | CriterionKind::DrillPeckAdequacy
        | CriterionKind::DrillPlungeFeed
        // Check 2a: report-only, no card.
        | CriterionKind::RubbingFloor
        // The vendor row depth: a row in "Other limits", no card.
        | CriterionKind::VendorDepth => None,
    }
}

fn criterion_distribution(
    kind: CriterionKind,
    status: &CriterionStatus<'_>,
    ctx: &ToolpathLoadContext<'_>,
    env: &GateEnv<'_>,
) -> Option<DistributionOutcome> {
    if status.state == LoadState::Unmodeled {
        return match status.unmodeled_reason {
            Some(UnmodeledReason::NotApplicableForOp(_)) => None,
            Some(reason) => Some(DistributionOutcome::NotMeasured(
                NotMeasuredReason::Unmodeled(reason.clone()),
            )),
            // Every `Unmodeled` arm carries a reason. Fail visible, not
            // clean, if one does not.
            None => Some(DistributionOutcome::NotMeasured(
                NotMeasuredReason::Unmodeled(UnmodeledReason::NotImplemented(
                    "the gate stated no reason".to_owned(),
                )),
            )),
        };
    }
    let samples = gate_population(DistributionMetric::Criterion(kind), ctx, env);
    let population = status.population.unwrap_or_else(|| {
        let offered = offered_count(ctx, env);
        GatePopulation::new(samples.len(), offered, PopulationUnit::Samples)
    });
    if population.is_vacuous() {
        return Some(DistributionOutcome::NotMeasured(
            NotMeasuredReason::Vacuous(population),
        ));
    }
    if samples.len() != population.contributing {
        // The sentry holds these equal. A difference here means a gate
        // changed its filter and this module did not follow.
        tracing::warn!(
            criterion = kind.label(),
            histogram_samples = samples.len(),
            gate_contributing = population.contributing,
            "cut-metric histogram population differs from the gate population"
        );
    }
    let floor = match &status.bound_source {
        Some(BoundSource::VendorChipBand {
            floor_mm_per_tooth, ..
        }) => *floor_mm_per_tooth,
        _ => None,
    };
    let histogram = Histogram::build(&samples, floor, status.bound, DEFAULT_BIN_COUNT);
    Some(DistributionOutcome::Measured(Box::new(
        MetricDistribution {
            metric: DistributionMetric::Criterion(kind),
            state: Some(status.state),
            bound_source: status.bound_source.clone(),
            population,
            histogram,
        },
    )))
}

fn engagement_distribution(
    ctx: &ToolpathLoadContext<'_>,
    env: &GateEnv<'_>,
) -> Option<DistributionOutcome> {
    // The same scope every side gate reads: `limits::scope` does not judge
    // a drill cycle (no continuous engagement).
    if !super::groups::headline_is_judged(ctx, crate::limits::LimitId::SpindlePower) {
        return None;
    }
    let Some(trace) = env.sim_trace else {
        return Some(DistributionOutcome::NotMeasured(
            NotMeasuredReason::Unmodeled(UnmodeledReason::SimulationRequired),
        ));
    };
    let any_arc_captured = trace.samples.iter().any(|s| {
        s.toolpath_id == ctx.toolpath_id()
            && s.is_cutting
            && s.engagement.radial_woc_fraction >= 0.02
            && s.arc_engagement_radians.is_some()
    });
    if !any_arc_captured {
        return Some(DistributionOutcome::NotMeasured(
            NotMeasuredReason::Unmodeled(UnmodeledReason::ArcEngagementNotCaptured),
        ));
    }
    let samples = gate_population(DistributionMetric::Engagement, ctx, env);
    let population = GatePopulation::new(
        samples.len(),
        offered_count(ctx, env),
        PopulationUnit::Samples,
    );
    if population.is_vacuous() {
        return Some(DistributionOutcome::NotMeasured(
            NotMeasuredReason::Vacuous(population),
        ));
    }
    let histogram = Histogram::build(&samples, None, None, DEFAULT_BIN_COUNT);
    Some(DistributionOutcome::Measured(Box::new(
        MetricDistribution {
            metric: DistributionMetric::Engagement,
            state: None,
            bound_source: None,
            population,
            histogram,
        },
    )))
}

/// The samples this toolpath emitted: the `offered` count the power,
/// deflection and depth gates state.
fn offered_count(ctx: &ToolpathLoadContext<'_>, env: &GateEnv<'_>) -> usize {
    env.sim_trace.map_or(0, |t| {
        t.samples
            .iter()
            .filter(|s| s.toolpath_id == ctx.toolpath_id())
            .count()
    })
}

/// **The gate population of one metric, in trace order.**
///
/// Each member passed the gate's own filters, and its value is the gate's
/// own per-sample value (see the module table). This function does not
/// read the verdict: when the gate refused (`Unmodeled`), the result can
/// be empty or can hold samples the gate never judged. Use
/// [`metric_distribution`] for a surface; this function is the population
/// half, public so a sentry can compare it with the gate.
#[must_use]
pub fn gate_population(
    metric: DistributionMetric,
    ctx: &ToolpathLoadContext<'_>,
    env: &GateEnv<'_>,
) -> Vec<PopulationSample> {
    let Some(trace) = env.sim_trace else {
        return Vec::new();
    };
    // P29-6 6d: the card bins the headline group, the population of the
    // headline verdict (`groups::populations`).
    let populations = super::groups::populations(ctx, Some(trace));
    let lookup = populations.of(ctx.headline_group());
    match metric {
        DistributionMetric::Criterion(CriterionKind::Chipload) => {
            chipload_population(trace, ctx, lookup)
        }
        DistributionMetric::Criterion(CriterionKind::Power) => {
            // The power gate refuses a material with no force line
            // (`Custom` included); so does this population.
            let Ok(line) = ctx.material().force_line() else {
                return Vec::new();
            };
            collect(lookup, |s| {
                let feed = super::effective_feed_for_sample(s, &trace.predicted_feeds);
                super::power::sample_power_kw(ctx.tool(), &line, s, feed)
            })
        }
        DistributionMetric::Criterion(CriterionKind::Deflection) => collect(lookup, |s| {
            let fz = super::deflection::deflection_feed_per_tooth_mm(
                s,
                ctx.tool(),
                &trace.predicted_feeds,
            );
            super::deflection::sample_tip_deflection_mm(ctx.tool(), ctx.material(), s, fz)
        }),
        DistributionMetric::Criterion(CriterionKind::DepthOfCut) => collect(lookup, |s| {
            super::depth::depth_number(s, ctx, env.machine, &trace.predicted_feeds)
        }),
        DistributionMetric::Engagement => collect(lookup, |s| {
            if !s.is_cutting || s.engagement.radial_woc_fraction < 0.02 {
                return None;
            }
            s.arc_engagement_radians.map(f64::to_degrees)
        }),
        // P17: the points of the deflection gate's population that have a
        // force; the filters are in `cut_points`, not copied here.
        DistributionMetric::CutForce => super::cut_force::cut_points(ctx, env)
            .into_iter()
            .filter_map(|p| {
                p.force_n.map(|value| PopulationSample {
                    value,
                    weight_s: p.weight_s,
                    move_index: p.move_index,
                    sample_index: p.sample_index,
                })
            })
            .collect(),
        DistributionMetric::Criterion(
            CriterionKind::GantryPush
            | CriterionKind::DrillChipWelding
            | CriterionKind::DrillPeckAdequacy
            | CriterionKind::DrillPlungeFeed
            | CriterionKind::RubbingFloor
            | CriterionKind::VendorDepth,
        ) => Vec::new(),
    }
}

/// Walk the headline group's samples in trace order. Keep each sample
/// that `value` accepts.
fn collect(
    population: super::groups::GroupPopulation<'_>,
    value: impl Fn(&crate::stock::simulation_cut::SimulationCutSample) -> Option<f64>,
) -> Vec<PopulationSample> {
    population
        .samples
        .iter()
        .filter_map(|&(i, s)| {
            Some(PopulationSample {
                value: value(s)?,
                weight_s: s.segment_time_s,
                move_index: s.move_index,
                sample_index: i,
            })
        })
        .collect()
}

/// The chipload gate's trip set of the headline group (`burn_samples` in
/// `chipload.rs`): the group's removing samples, less the samples with no
/// chip model and the samples with no `rpm × flutes` divisor.
fn chipload_population(
    trace: &SimulationCutTrace,
    ctx: &ToolpathLoadContext<'_>,
    population: super::groups::GroupPopulation<'_>,
) -> Vec<PopulationSample> {
    population
        .samples
        .iter()
        .copied()
        // The gate's sample-validity predicate: a sample with no chip model
        // or of air class does not reach its comparison.
        .filter(|(_, s)| super::chipload::has_chip_number(s))
        .filter_map(|(i, s)| {
            // P11b2: the gate's measure, the peak chip (a sample with no
            // divisor or, on a thinning cut, no engagement is not in the
            // gate's trip set either).
            let reading = super::display::peak_chip_per_tooth(
                s,
                &trace.predicted_feeds,
                ctx.tool(),
                // P29-6: the gate's own rule, the body cut's thinning.
                ctx.body_facts().thins_chip(),
            )
            .ok()?;
            Some(PopulationSample {
                value: reading.peak_chip_mm,
                weight_s: s.segment_time_s,
                move_index: s.move_index,
                sample_index: i,
            })
        })
        .collect()
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    fn pop(values: &[f64]) -> Vec<PopulationSample> {
        values
            .iter()
            .enumerate()
            .map(|(i, &value)| PopulationSample {
                value,
                weight_s: 0.1,
                move_index: i,
                sample_index: i,
            })
            .collect()
    }

    #[test]
    fn edges_are_one_more_than_bins_and_weights_sum_to_total() {
        let h = Histogram::build(
            &pop(&[0.01, 0.02, 0.03, 0.04, 0.05]),
            Some(0.02),
            Some(0.04),
            8,
        );
        assert_eq!(h.edges.len(), h.weights_s.len() + 1);
        assert_eq!(h.weights_s.len(), 10);
        assert_eq!(h.counts.iter().sum::<usize>(), 5);
        let sum: f64 = h.weights_s.iter().sum();
        assert!((sum - h.total_s).abs() < 1e-12);
        assert!((h.below_s - 0.1).abs() < 1e-12, "0.01 is below the floor");
        assert!((h.above_s - 0.1).abs() < 1e-12, "0.05 is above the ceiling");
        assert!((h.in_band_s - 0.3).abs() < 1e-12);
        assert!(h.edges.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn the_range_follows_the_data_and_keeps_a_far_bound_apart() {
        // 2026-09-24 follow-up: the bins cover the data, not the bound. A
        // ceiling four times the peak used to put every sample in one bin.
        let h = Histogram::build(&pop(&[1.0, 1.1, 1.2]), None, Some(5.0), 4);
        assert!(*h.edges.last().unwrap() < 5.0, "the edges stop at the data");
        assert_eq!(h.ceiling, Some(5.0), "the bound stays a separate field");
        assert_eq!(h.below_s, 0.0, "no floor, so nothing is below");
        assert!((h.in_band_s - h.total_s).abs() < 1e-12);
        let occupied = h.counts.iter().filter(|&&c| c > 0).count();
        assert!(occupied >= 3, "three distinct values keep three bins");
    }

    #[test]
    fn a_bound_below_every_value_still_sorts_the_shares() {
        let h = Histogram::build(&pop(&[1.0, 1.1, 1.2]), Some(0.2), None, 4);
        assert_eq!(*h.edges.first().unwrap(), 1.0);
        assert_eq!(h.below_s, 0.0);
        let h = Histogram::build(&pop(&[1.0, 1.1, 1.2]), None, Some(0.2), 4);
        assert!(
            (h.above_s - h.total_s).abs() < 1e-12,
            "every value is above"
        );
    }

    #[test]
    fn equal_values_do_not_divide_by_zero() {
        let h = Histogram::build(&pop(&[2.0, 2.0, 2.0]), None, None, 24);
        assert!(h.edges.iter().all(|e| e.is_finite()));
        assert_eq!(h.counts.iter().sum::<usize>(), 3);
    }

    #[test]
    fn first_move_is_the_first_in_trace_order() {
        let h = Histogram::build(&pop(&[0.5, 0.5, 0.5, 1.0]), None, None, 2);
        let bin = h.counts.iter().position(|&c| c == 3).unwrap();
        assert_eq!(h.first_move_per_bin[bin], Some(0));
    }
}
