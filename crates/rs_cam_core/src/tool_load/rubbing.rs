//! **The rubbing floor after the simulation, and the groove reading.**
//! Chip evacuation research 2026-11-24
//! (`planning/research_2026-11-24/CHIP_EVACUATION.md`, metrics 1 to 3), after
//! the operator's cut of 2026-11-23: a 20 degree V-bit packed its channels.
//!
//! ## Check 2a: the rubbing floor of the samples
//!
//! Before the simulation the envelope judges the planned PEAK chip of each
//! declared cut against the rubbing floor (`feeds::planned::RubbingFloorPlanned`).
//! This gate judges the samples of each cut group with the same chip and the
//! same floor:
//!
//! - The chip of a sample is the PEAK chip of the chip gate,
//!   [`super::display::peak_chip_per_tooth`], on the samples that pass the
//!   chip gate's validity test (`chipload::has_chip_number`).
//! - The floor is [`crate::feeds::rubbing_floor_at`] of the row that the chip
//!   gate matches (`chipload::matched_chip_envelope`): `min(0.025, band
//!   minimum)`, else the constant. The constant
//!   [`crate::feeds::RUBBING_FLOOR_MM_TOOTH`] is a repo rule with no primary
//!   source; every row says so.
//! - The reading holds the share of the samples, and the share of the
//!   removed volume, whose peak chip is below the floor.
//! - The state is `Exceeds` when the median peak chip is below the floor
//!   (more than half the samples rub). The low side of the chip gate reads
//!   the same statistic on the same samples (the sorted peak chip at index
//!   `n / 2`); this gate applies no tolerance band.
//!
//! The gate is report-only: it is not a criterion
//! (`ToolpathLoadVerdict::criteria`), so it gives no export warning, and its
//! bound ([`super::verdict::BoundSource::RubbingFloor`]) does not gate
//! (sentry `a_weak_bound_cannot_refuse_an_export_g_s4weak`). Its rows reach
//! every surface through `limits::rows_of_verdict`.
//!
//! ## Check 3: the groove reading
//!
//! On the samples where both sides of the tool cut, the reading states:
//!
//! - the groove ratio `ap / top width`: the engaged depth over the width of
//!   the section at the top of the cut
//!   ([`crate::feeds::section::EngagedSection::top_width_mm`]);
//! - the depth in tool diameters (the Amana V-groove derates, S1) and in
//!   shares of the flute length (Sandvik, about 70 %, S2), as context only;
//! - the chip ejection rate: the solid removal rate of those samples times
//!   the chip bulking factor `B` ([`BULKING_COMPACTED_OAK`] to
//!   [`BULKING_FREE_OAK`]).
//!
//! No source gives a wood threshold for any of these numbers, so the groove
//! reading never changes a state.
//!
//! ## Both sides cut
//!
//! The simulation measures the arc from the radial width, `arc = acos(1 - 2
//! radial)` (`dexel_stock::stamping`). A cell enters the width only when the
//! tool covers it to `PERP_COVERAGE_GATE` (0.95), so a full slot reads a
//! width short of the engaged diameter. [`full_slot_radial_shortfall`] bounds
//! that shortfall from the cell of the run; a sample cuts on both sides when
//! its radial width is within the shortfall of 1. When the shortfall reaches
//! one half, the grid cannot tell a slot from a half immersion, and the
//! sample counts as not resolved.

use serde::{Deserialize, Serialize};

use crate::feeds::RubbingFloorSource;
use crate::material::FormulaConstant;
use crate::stock::simulation_cut::SimulationCutSample;
use crate::tool::MillingCutter;

use super::verdict::{
    BoundSource, CriterionKind, CriterionStatus, ExceededCriterion, GatePopulation, LoadState,
    PopulationUnit, UnmodeledReason,
};
use super::{GateEnv, ToolpathLoadContext};

/// The repo copy of the chip evacuation research, which prints every
/// constant of this module.
const CHIP_EVACUATION_NOTE: &str = "planning/research_2026-11-24/CHIP_EVACUATION.md";

/// The chip bulking factor of compacted oak sawdust: about 2 x the solid
/// volume at the maximal permissible gullet filling. Bariska et al. 2016,
/// BioResources 11(4) 9811-9822, pp. 9815, 9819 (S6 of the note).
pub const BULKING_COMPACTED_OAK: FormulaConstant = FormulaConstant::cited(
    "tool_load.rubbing.BULKING_COMPACTED_OAK",
    2.0,
    CHIP_EVACUATION_NOTE,
    "at maximal permissible gullet filling ≈ 2 ×",
);

/// The chip bulking factor of free oak sawdust: about 6 x the solid volume.
/// Bariska et al. 2016 (S6 of the note).
pub const BULKING_FREE_OAK: FormulaConstant = FormulaConstant::cited(
    "tool_load.rubbing.BULKING_FREE_OAK",
    6.0,
    CHIP_EVACUATION_NOTE,
    "Free oak sawdust ≈ 6 × solid volume",
);

/// The low end of the loose sawdust bulking factor, by species and
/// conditions. Matsumura et al. 2004, Wood Industry 59(12) 591-594 (S7 of
/// the note; the abstract).
pub const BULKING_LOOSE_LOW: FormulaConstant = FormulaConstant::cited(
    "tool_load.rubbing.BULKING_LOOSE_LOW",
    3.1,
    CHIP_EVACUATION_NOTE,
    "Bulking factor 3.1–5.2",
);

/// The high end of the loose sawdust bulking factor. Matsumura et al. 2004
/// (S7 of the note).
pub const BULKING_LOOSE_HIGH: FormulaConstant = FormulaConstant::cited(
    "tool_load.rubbing.BULKING_LOOSE_HIGH",
    5.2,
    CHIP_EVACUATION_NOTE,
    "Bulking factor 3.1–5.2",
);

/// The V-groove depth of the Amana chart with no feed derate, in tool
/// diameters (S1 of the note: depth 2 x D takes -25 %, 3 x D -50 %).
/// Context only.
pub const AMANA_VGROOVE_DEPTH_D: FormulaConstant = FormulaConstant::cited(
    "tool_load.rubbing.AMANA_VGROOVE_DEPTH_D",
    1.0,
    CHIP_EVACUATION_NOTE,
    "depth 1 × tool diameter",
);

/// The axial depth of a slot as a share of the edge length, Sandvik
/// Coromant (S2 of the note). Context only.
pub const SANDVIK_SLOT_EDGE_SHARE: FormulaConstant = FormulaConstant::cited(
    "tool_load.rubbing.SANDVIK_SLOT_EDGE_SHARE",
    0.70,
    CHIP_EVACUATION_NOTE,
    "around 70% of the edge length",
);

/// **The largest radial shortfall of a full slot on the dexel grid**, as a
/// share of the engaged diameter `d_eng_mm`, for the cell `cell_mm`.
///
/// Derivation: a cell enters the perpendicular extent only when the tool
/// covers it to 0.95 (`PERP_COVERAGE_GATE`). A square of side `c` lies inside
/// the disk when its centre is half a diagonal, `c sqrt(2) / 2`, inside the
/// edge (the worst orientation). The grid puts a centre within one more half
/// diagonal of that line. So each side loses at most `c sqrt(2)`, and the
/// width loses at most `2 sqrt(2) c`. Calibration: the dexel test of a Ø10
/// full slot at a 0.25 mm cell reads a radial width of about 0.95; the bound
/// is `1 - 0.0707`.
#[must_use]
pub fn full_slot_radial_shortfall(cell_mm: f64, d_eng_mm: f64) -> Option<f64> {
    (cell_mm.is_finite() && cell_mm > 0.0 && d_eng_mm.is_finite() && d_eng_mm > 0.0)
        .then(|| 2.0 * std::f64::consts::SQRT_2 * cell_mm / d_eng_mm)
}

/// How the grid classifies one sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotClass {
    /// The radial width is within the full-slot shortfall of 1.
    BothSides,
    /// The radial width is below that line.
    OneSide,
    /// The shortfall is one half or more: a slot and a half immersion read
    /// the same on this grid.
    NotResolved,
}

/// The class of a sample of radial width `radial` (a share of the engaged
/// diameter) on the cell `cell_mm`. `None` when the cell or the diameter is
/// not positive.
#[must_use]
pub fn slot_class(radial: f64, cell_mm: f64, d_eng_mm: f64) -> Option<SlotClass> {
    let shortfall = full_slot_radial_shortfall(cell_mm, d_eng_mm)?;
    // The shortfall reaches one half exactly where the one resolution rule
    // says the cell cannot resolve the width (`width_resolved`).
    Some(
        if !crate::limits::resolution::width_resolved(cell_mm, d_eng_mm) {
            SlotClass::NotResolved
        } else if radial >= 1.0 - shortfall {
            SlotClass::BothSides
        } else {
            SlotClass::OneSide
        },
    )
}

/// **The groove reading of one group** (check 3). Report only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrooveReading {
    /// The cell of the run (mm) that sets the both-sides tolerance; `None`
    /// when the trace does not state it (then no sample is classified).
    pub cell_mm: Option<f64>,
    /// The samples with an engagement that the reading classified.
    pub classified_samples: usize,
    /// The samples where both sides of the tool cut.
    pub both_sides_samples: usize,
    /// The samples that the grid cannot classify ([`SlotClass::NotResolved`]).
    pub not_resolved_samples: usize,
    /// The narrowest engaged diameter (mm) of the samples that the grid
    /// cannot classify; `None` when every sample is classified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_resolved_narrowest_mm: Option<f64>,
    /// The share of the removed volume of the classified samples that the
    /// both-sides samples removed.
    pub both_sides_volume_share: f64,
    /// The largest groove ratio `ap / top width` over the both-sides
    /// samples, and its sample.
    pub peak_ratio: Option<GroovePeak>,
    /// The largest engaged depth over the tool diameter on the both-sides
    /// samples (the unit of the Amana rule).
    pub peak_depth_over_diameter: Option<f64>,
    /// The largest engaged depth over the flute length on the both-sides
    /// samples (the unit of the Sandvik rule).
    pub peak_depth_over_flute: Option<f64>,
    /// The share of the both-sides volume deeper than the Amana depth
    /// ([`AMANA_VGROOVE_DEPTH_D`] x D).
    pub volume_share_past_amana: f64,
    /// The share of the both-sides volume deeper than the Sandvik depth
    /// ([`SANDVIK_SLOT_EDGE_SHARE`] x the flute length).
    pub volume_share_past_sandvik: f64,
    /// The solid removal rate of the both-sides samples (mm^3/s): their
    /// removed volume over their time.
    pub solid_rate_mm3_s: Option<f64>,
    /// The chip ejection rate that the groove asks for (mm^3/s): the solid
    /// rate times [`BULKING_COMPACTED_OAK`] and [`BULKING_FREE_OAK`].
    pub ejection_rate_mm3_s: Option<[f64; 2]>,
}

/// The sample of the largest groove ratio.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GroovePeak {
    /// `ap / top width`.
    pub ratio: f64,
    /// The engaged depth (mm).
    pub depth_mm: f64,
    /// The width of the section at the top of the cut (mm).
    pub top_width_mm: f64,
    /// The index of the sample in the trace.
    pub sample_index: usize,
}

/// **The rubbing reading of one group** (check 2a, with the groove reading).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RubbingReading {
    /// The rubbing floor (mm per tooth).
    pub floor_mm_per_tooth: f64,
    /// The bound that set the floor.
    pub floor_source: RubbingFloorSource,
    /// The median peak chip of the samples with a chip (mm per tooth);
    /// `None` when no sample has a chip.
    pub median_peak_chip_mm: Option<f64>,
    /// The lowest peak chip (mm per tooth) and its sample index.
    pub lowest_peak_chip: Option<(f64, usize)>,
    /// The samples with a chip whose peak chip is below the floor.
    pub samples_below: usize,
    /// `samples_below` over the samples with a chip.
    pub sample_share_below: f64,
    /// The removed volume of the samples below the floor over the removed
    /// volume of the samples with a chip.
    pub volume_share_below: f64,
    /// The samples with a chip over the removing samples of the group.
    pub population: GatePopulation,
    /// The groove reading of the same group.
    pub groove: GrooveReading,
}

/// **The verdict of the rubbing gate for one group.** Report-only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum RubbingVerdict {
    /// The median peak chip is at or above the floor (or no sample has a
    /// chip: a vacuous reading, read `population`).
    Within { reading: Box<RubbingReading> },
    /// The median peak chip is below the floor.
    Exceeds { reading: Box<RubbingReading> },
    /// No reading.
    Unmodeled { reason: UnmodeledReason },
}

impl RubbingVerdict {
    /// The coarse state.
    #[must_use]
    pub fn state(&self) -> LoadState {
        match self {
            Self::Within { .. } => LoadState::Within,
            Self::Exceeds { .. } => LoadState::Exceeds,
            Self::Unmodeled { .. } => LoadState::Unmodeled,
        }
    }

    /// The reading, when the gate made one.
    #[must_use]
    pub fn reading(&self) -> Option<&RubbingReading> {
        match self {
            Self::Within { reading } | Self::Exceeds { reading } => Some(reading),
            Self::Unmodeled { .. } => None,
        }
    }

    /// The reason of an `Unmodeled` verdict.
    #[must_use]
    pub fn unmodeled_reason(&self) -> Option<&UnmodeledReason> {
        match self {
            Self::Unmodeled { reason } => Some(reason),
            Self::Within { .. } | Self::Exceeds { .. } => None,
        }
    }

    /// The generic row: the median peak chip against the floor. The bound
    /// does not gate ([`BoundSource::RubbingFloor`]).
    #[must_use]
    pub fn as_criterion_status(&self) -> CriterionStatus<'_> {
        let state = self.state();
        let reading = self.reading();
        CriterionStatus {
            kind: CriterionKind::RubbingFloor,
            group: None,
            state,
            confidence: None,
            unmodeled_reason: self.unmodeled_reason(),
            sample_range: reading
                .and_then(|r| r.lowest_peak_chip)
                .map(|(_, i)| i..i + 1),
            population: reading.map(|r| r.population),
            deepest: None,
            display_peak: reading.and_then(|r| r.median_peak_chip_mm),
            unit: CriterionKind::RubbingFloor.unit(),
            bound: reading.map(|r| r.floor_mm_per_tooth),
            bound_source: reading.map(|r| BoundSource::RubbingFloor {
                floor_mm_per_tooth: r.floor_mm_per_tooth,
                source: r.floor_source,
            }),
            exceeded: (state == LoadState::Exceeds).then(ExceededCriterion::rubbing_floor),
        }
    }

    /// F197: `SimulationRequired` becomes `StaleSimulation`.
    pub(super) fn mark_stale(&mut self) {
        match self {
            Self::Unmodeled { reason } => {
                if matches!(reason, UnmodeledReason::SimulationRequired) {
                    *reason = UnmodeledReason::StaleSimulation;
                }
            }
            Self::Within { .. } | Self::Exceeds { .. } => {}
        }
    }

    /// The clauses of the row detail: the two shares, the source status of
    /// the floor, and the groove reading. Every surface reads them through
    /// the row (`limits::rows_of_verdict`).
    #[must_use]
    pub fn detail_clauses(&self) -> Vec<String> {
        let Some(r) = self.reading() else {
            return Vec::new();
        };
        let mut out = vec![
            format!(
                "below the rubbing floor: {} of the samples, {} of the removed volume",
                percent(r.sample_share_below),
                percent(r.volume_share_below)
            ),
            format!("the floor is {}", r.floor_source.describe()),
        ];
        if let Some((chip, _)) = r.lowest_peak_chip {
            out.push(format!("lowest peak chip {chip:.4} mm/tooth"));
        }
        out.extend(r.groove.clauses());
        out
    }
}

impl GrooveReading {
    /// The note of the samples that the cell cannot classify, by the one
    /// resolution rule (`limits::resolution`); `None` when every sample is
    /// classified or no cell is stated.
    #[must_use]
    pub fn not_resolved_note(&self) -> Option<crate::limits::resolution::NotResolved> {
        use crate::limits::resolution::{Measure, NotResolved, width_max_cell_mm};
        let cell_mm = self.cell_mm?;
        let narrowest = self.not_resolved_narrowest_mm?;
        (self.not_resolved_samples > 0).then(|| NotResolved {
            measure: Measure::GrooveRatio,
            feature_mm: narrowest,
            cell_mm,
            needs_cell_mm: Some(width_max_cell_mm(narrowest)),
            samples: Some((self.not_resolved_samples, self.classified_samples)),
            error_mm: None,
        })
    }

    /// The groove clauses of a row. No clause holds a bound: the numbers are
    /// context only.
    #[must_use]
    pub fn clauses(&self) -> Vec<String> {
        let Some(cell) = self.cell_mm else {
            return vec![
                "groove: the trace states no cell size, so no sample is classified".into(),
            ];
        };
        // The one resolution rule (operator ruling 2026-11-25): the samples
        // the cell cannot classify, in the shared text shape.
        let note = self.not_resolved_note().map(|n| n.text());
        if self.both_sides_samples == 0 {
            let mut out = vec![format!(
                "groove: no sample cuts on both sides ({} classified at a {cell:.3} mm cell)",
                self.classified_samples
            )];
            out.extend(note);
            return out;
        }
        let mut out = vec![format!(
            "groove: {} samples cut on both sides, {} of the classified volume",
            self.both_sides_samples,
            percent(self.both_sides_volume_share)
        )];
        out.extend(note);
        if let Some(p) = self.peak_ratio {
            out.push(format!(
                "groove ratio depth / top width up to {:.2} ({:.2} mm / {:.2} mm)",
                p.ratio, p.depth_mm, p.top_width_mm
            ));
        }
        if let Some(d) = self.peak_depth_over_diameter {
            out.push(format!(
                "depth up to {d:.2} x D; {} of the groove volume past {:.0} x D \
                 (Amana V-groove: 2 x D takes -25 % feed, 3 x D -50 %; context, not a limit)",
                percent(self.volume_share_past_amana),
                AMANA_VGROOVE_DEPTH_D.value
            ));
        }
        if let Some(f) = self.peak_depth_over_flute {
            out.push(format!(
                "depth up to {} of the flute length; {} of the groove volume past {} \
                 (Sandvik slot depth; context, not a limit)",
                percent(f),
                percent(self.volume_share_past_sandvik),
                percent(SANDVIK_SLOT_EDGE_SHARE.value)
            ));
        }
        if let (Some(q), Some([lo, hi])) = (self.solid_rate_mm3_s, self.ejection_rate_mm3_s) {
            out.push(format!(
                "chip ejection {lo:.0} to {hi:.0} mm^3/s: solid rate {q:.1} mm^3/s x bulking \
                 {:.0} (compacted) to {:.0} (free oak sawdust, Bariska et al. 2016; loose \
                 {:.1} to {:.1}, Matsumura et al. 2004); the groove holds 1/B of its chips",
                BULKING_COMPACTED_OAK.value,
                BULKING_FREE_OAK.value,
                BULKING_LOOSE_LOW.value,
                BULKING_LOOSE_HIGH.value
            ));
        }
        out
    }
}

/// A share in words: "< 0.1 %" for a share above 0 under one thousandth.
fn percent(share: f64) -> String {
    let pct = share * 100.0;
    if pct > 0.0 && pct < 0.1 {
        "< 0.1 %".to_owned()
    } else {
        format!("{pct:.1} %")
    }
}

/// The rubbing floor of the row that the chip gate matches, and its source.
/// With no matched row the floor is the constant.
fn floor_of(ctx: &ToolpathLoadContext<'_>, row_key_depth_mm: f64) -> (f64, RubbingFloorSource) {
    let tool = ctx.tool();
    let key_mm = crate::feeds::geometry::lut_key_diameter_for_cutter(tool, row_key_depth_mm);
    let row =
        super::chipload::matched_chip_envelope(tool, ctx.material(), ctx.chip_row_key(), key_mm);
    let printed = row
        .as_ref()
        .map(crate::feeds::vendor_lookup::LookupResult::printed_chipload);
    let (band, point) = match printed {
        Some(crate::feeds::vendor_lookup::PrintedChipload::Band { min_mm, max_mm }) => (
            Some(crate::feeds::ChiploadBounds {
                min_mm_per_tooth: min_mm,
                max_mm_per_tooth: max_mm,
            }),
            None,
        ),
        Some(crate::feeds::vendor_lookup::PrintedChipload::Point { value_mm }) => {
            (None, Some(value_mm))
        }
        Some(crate::feeds::vendor_lookup::PrintedChipload::Unpublished) | None => (None, None),
    };
    crate::feeds::rubbing_floor_at(band, point)
}

/// The judge of one group (`groups::judge_by_group`).
pub(super) fn judge(
    ctx: &ToolpathLoadContext<'_>,
    env: &GateEnv<'_>,
    population: super::groups::GroupPopulation<'_>,
) -> RubbingVerdict {
    let Some(trace) = env.sim_trace else {
        return RubbingVerdict::Unmodeled {
            reason: UnmodeledReason::SimulationRequired,
        };
    };
    if population.toolpath.removing_samples == 0 {
        let reason = if population.toolpath.toolpath_samples > 0 {
            UnmodeledReason::AllSamplesAirCutOrRapid
        } else {
            UnmodeledReason::SimulationRequired
        };
        return RubbingVerdict::Unmodeled { reason };
    }
    let (floor, floor_source) = floor_of(ctx, population.toolpath.row_key_depth_mm);
    let tool = ctx.tool();
    let thinning = ctx.body_facts().thins_chip();
    // One pass: the peak chip and the volume of each sample with a chip.
    let mut chips: Vec<(f64, f64, usize)> = Vec::with_capacity(population.samples.len());
    for &(i, s) in population.samples {
        if !super::chipload::has_chip_number(s) {
            continue;
        }
        let Ok(reading) =
            super::display::peak_chip_per_tooth(s, &trace.predicted_feeds, tool, thinning)
        else {
            continue;
        };
        if reading.peak_chip_mm.is_finite() {
            chips.push((reading.peak_chip_mm, s.removed_volume_est_mm3.max(0.0), i));
        }
    }
    let with_chip = chips.len();
    let volume_all: f64 = chips.iter().map(|c| c.1).sum();
    let below: Vec<&(f64, f64, usize)> = chips.iter().filter(|c| c.0 < floor).collect();
    let volume_below: f64 = below.iter().map(|c| c.1).sum();
    let lowest_peak_chip = chips
        .iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|c| (c.0, c.2));
    let mut sorted: Vec<f64> = chips.iter().map(|c| c.0).collect();
    sorted.sort_by(f64::total_cmp);
    let median_peak_chip_mm = median(&sorted);
    let share = |num: f64, den: f64| if den > 0.0 { num / den } else { 0.0 };
    #[expect(
        clippy::cast_precision_loss,
        reason = "sample counts are far below 2^52"
    )]
    let sample_share_below = share(below.len() as f64, with_chip as f64);
    let reading = Box::new(RubbingReading {
        floor_mm_per_tooth: floor,
        floor_source,
        median_peak_chip_mm,
        lowest_peak_chip,
        samples_below: below.len(),
        sample_share_below,
        volume_share_below: share(volume_below, volume_all),
        population: GatePopulation::new(
            with_chip,
            population.samples.len(),
            PopulationUnit::Samples,
        ),
        groove: groove_of(ctx, trace, population.samples),
    });
    match median_peak_chip_mm {
        Some(m) if m < floor => RubbingVerdict::Exceeds { reading },
        Some(_) | None => RubbingVerdict::Within { reading },
    }
}

/// The median of sorted values: the value at index `n / 2` (the upper
/// middle for an even count), the statistic of the chip gate's low side
/// (`chipload::judge`, `median_sample`). `None` for none.
fn median(sorted: &[f64]) -> Option<f64> {
    sorted.get(sorted.len() / 2).copied()
}

/// The groove reading of the samples of one group (check 3).
fn groove_of(
    ctx: &ToolpathLoadContext<'_>,
    trace: &crate::stock::simulation_cut::SimulationCutTrace,
    samples: &[(usize, &SimulationCutSample)],
) -> GrooveReading {
    let tool = ctx.tool();
    let cell_mm = trace
        .provenance
        .as_ref()
        .and_then(|p| p.column_grid_cell_mm)
        .filter(|c| c.is_finite() && *c > 0.0);
    let mut out = GrooveReading {
        cell_mm,
        classified_samples: 0,
        both_sides_samples: 0,
        not_resolved_samples: 0,
        not_resolved_narrowest_mm: None,
        both_sides_volume_share: 0.0,
        peak_ratio: None,
        peak_depth_over_diameter: None,
        peak_depth_over_flute: None,
        volume_share_past_amana: 0.0,
        volume_share_past_sandvik: 0.0,
        solid_rate_mm3_s: None,
        ejection_rate_mm3_s: None,
    };
    let Some(cell) = cell_mm else {
        return out;
    };
    let diameter = tool.diameter();
    let flute = tool.body().flute_length_mm();
    let amana_depth = AMANA_VGROOVE_DEPTH_D.value * diameter;
    let sandvik_depth = SANDVIK_SLOT_EDGE_SHARE.value * flute;
    let (mut vol_classified, mut vol_slot, mut time_slot) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut vol_amana, mut vol_sandvik) = (0.0_f64, 0.0_f64);
    for &(i, s) in samples {
        let Some(e) = crate::feeds::engagement::Engagement::from_sample(s, tool) else {
            continue;
        };
        let Some(class) = slot_class(s.engagement.radial_woc_fraction, cell, e.d_eng_mm()) else {
            continue;
        };
        out.classified_samples += 1;
        let volume = s.removed_volume_est_mm3.max(0.0);
        vol_classified += volume;
        match class {
            SlotClass::OneSide => continue,
            SlotClass::NotResolved => {
                out.not_resolved_samples += 1;
                let d = e.d_eng_mm();
                out.not_resolved_narrowest_mm =
                    Some(out.not_resolved_narrowest_mm.map_or(d, |n| n.min(d)));
                continue;
            }
            SlotClass::BothSides => {}
        }
        out.both_sides_samples += 1;
        vol_slot += volume;
        time_slot += s.segment_time_s.max(0.0);
        let ap = e.ap_mm();
        // A both-sides sample cuts the full width of the cutter at its
        // depth. The measured width is censored short of it (the shortfall
        // above), so the groove reads the section at `ae = d_eng`, not the
        // measured `ae`.
        let top = crate::feeds::section::EngagedSection::side_cut(
            tool.to_geometry_hint(),
            diameter,
            ap,
            e.d_eng_mm(),
            e.d_eng_mm(),
            std::f64::consts::PI,
        )
        .top_width_mm();
        if top > 0.0 {
            let ratio = ap / top;
            if out.peak_ratio.is_none_or(|p| ratio > p.ratio) {
                out.peak_ratio = Some(GroovePeak {
                    ratio,
                    depth_mm: ap,
                    top_width_mm: top,
                    sample_index: i,
                });
            }
        }
        if diameter > 0.0 {
            let d = ap / diameter;
            out.peak_depth_over_diameter =
                Some(out.peak_depth_over_diameter.map_or(d, |p| p.max(d)));
        }
        if flute > 0.0 {
            let f = ap / flute;
            out.peak_depth_over_flute = Some(out.peak_depth_over_flute.map_or(f, |p| p.max(f)));
        }
        if ap > amana_depth {
            vol_amana += volume;
        }
        if flute > 0.0 && ap > sandvik_depth {
            vol_sandvik += volume;
        }
    }
    let share = |num: f64, den: f64| if den > 0.0 { num / den } else { 0.0 };
    out.both_sides_volume_share = share(vol_slot, vol_classified);
    out.volume_share_past_amana = share(vol_amana, vol_slot);
    out.volume_share_past_sandvik = share(vol_sandvik, vol_slot);
    if time_slot > 0.0 {
        let q = vol_slot / time_slot;
        out.solid_rate_mm3_s = Some(q);
        out.ejection_rate_mm3_s =
            Some([q * BULKING_COMPACTED_OAK.value, q * BULKING_FREE_OAK.value]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortfall_admits_the_calibrated_full_slot() {
        // The dexel test `full_slot_linear_cut_captures_half_turn_arc`: a
        // Ø10 full slot at a 0.25 mm cell reads a radial width near 0.95.
        assert_eq!(slot_class(0.95, 0.25, 10.0), Some(SlotClass::BothSides));
        // `half_width_linear_cut_captures_quarter_turn_arc`: 0.5 is one side.
        assert_eq!(slot_class(0.5, 0.25, 10.0), Some(SlotClass::OneSide));
    }

    #[test]
    fn a_narrow_groove_on_a_coarse_cell_is_not_resolved() {
        // 2 sqrt(2) x 0.25 / 1.09 = 0.65 >= 0.5.
        assert_eq!(slot_class(1.0, 0.25, 1.09), Some(SlotClass::NotResolved));
        assert_eq!(slot_class(1.0, 0.0, 1.09), None);
    }

    #[test]
    fn the_median_of_an_even_count_is_the_upper_middle() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[1.0, 2.0, 4.0]), Some(2.0));
        assert_eq!(median(&[1.0, 2.0, 4.0, 8.0]), Some(4.0));
    }
}
