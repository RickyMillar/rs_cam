//! **The vendor row depth gate: the depth that cut against the depth that
//! the vendor row prints for the tool.** The finish depth gap (operator
//! report 2026-12-07).
//!
//! ## The gap
//!
//! On the Wanaka job a scallop finish with an R1 tapered ball met stock
//! that an earlier op had not cut, and slotted through it: the simulation
//! measured a peak depth of 5.75 mm. The depth row (the force budget,
//! [`super::depth`]) has no bound on a one-sided finish pass (feeds matrix
//! R2, row `P28-02`), so it said "depth no limit here", and no row, no
//! finding and no export warning named the cut. The width x depth chart
//! drew the vendor depth line at the same time, so the number existed and
//! no gate read it.
//!
//! ## The bound
//!
//! The depth ceiling that the matched vendor row prints for the tool,
//! [`crate::feeds::cutter_constraints::vendor_ap_ceiling_mm`]: the row's
//! `ap_max_factor` times the LUT key diameter (the tip of a tapered ball,
//! ruling A1), or its `ap_max_mm`, the tighter. It is the number of the
//! drawn `LimitKind::VendorAxial` line and of the planned rows of
//! `LimitId::VendorAxial`. The SpeTool tapered chart prints "a cutting
//! depth that is equal to or less than the bit's diameter" (stored text
//! `data/vendor_lut/sources/spetool_2d3d_tapered.txt`), so the R1 tool has a
//! 2 mm ceiling. The bound is printed, so it gates
//! ([`super::verdict::BoundSource::VendorDepth`]): an exceedance is a
//! criterion and an export warning (K6: it warns, it never refuses).
//!
//! ## The scope: cuts with no force-budget depth (operator ruling 2026-12-07)
//!
//! Option A: the gate judges only a cut that has no force-budget depth
//! (`RigidityProfile::force_budget_of` gives `NoDepthLimit::FinishPass`, row
//! `P28-02`). A roughing cut, a slot and an entry keep the force budget as
//! their depth bound and get `ForceBudgetCut` (a row with no number). The
//! vendor depth table allows a roughing cut past 1 x D at a lower chip, so
//! the printed 1 x D would contradict the proposals of Suggest there.
//!
//! ## No role factor
//!
//! A finishing pass is expected to remove only its allowance. No source in
//! the repo states a factor over the allowance past which a finish depth is
//! a role mismatch: a rest finish legitimately cuts the cusps of the tool
//! before it, which are deeper than the stated leave. So the gate reads the
//! vendor ceiling only. An exceedance says that the finish met stock an
//! earlier pass left.
//!
//! ## The quantity
//!
//! `axial_engagement_mm`, the engaged depth of each removing sample (the
//! quantity of the depth gate, M4-A). The verdict judges the deepest sample
//! of the group. The comparison widens the ceiling by
//! [`super::depth::DEXEL_DEPTH_RESOLUTION_MM`] (the `f32` noise of the
//! dexel stock).
//!
//! ## No number
//!
//! No vendor row, or a row that prints no depth, gives `Unmodeled`. That
//! row is visible in the rows of every surface, and it joins no criterion
//! (`ToolpathLoadVerdict::criteria`): the chip gate already states a
//! missing row, and a row with no printed depth is a vendor fact that no
//! operator action fills.

use serde::{Deserialize, Serialize};

use super::verdict::{
    BoundSource, ChiploadStatistic, Confidence, CriterionKind, CriterionStatus, ExceededCriterion,
    GatePopulation, LoadState, PopulationUnit, SampleEvidence, UnmodeledReason,
};

/// The depth ceiling that the vendor row prints for the tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VendorDepthCeiling {
    /// The ceiling (mm).
    pub cap_mm: f64,
    /// The observation id of the vendor row.
    pub row: String,
    /// The LUT key diameter that the row's factor multiplies (mm).
    pub key_diameter_mm: f64,
}

/// The role of the cut of the group, in the words of the verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutPass {
    /// The cut has no force-budget depth because it is a finish pass
    /// (`NoDepthLimit::FinishPass`): a finish is expected to remove only
    /// its allowance.
    Finish,
    /// Every other cut.
    Removal,
}

/// The verdict of the vendor row depth gate for one group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum VendorDepthVerdict {
    /// The deepest sample is at or under the ceiling.
    Within {
        /// The deepest `axial_engagement_mm` of the group. Read
        /// [`GatePopulation::is_vacuous`] before this.
        peak_mm: f64,
        ceiling: VendorDepthCeiling,
        role: CutPass,
        evidence: SampleEvidence,
        confidence: Confidence,
    },
    /// The deepest sample is past the ceiling.
    Exceeds {
        peak_mm: f64,
        ceiling: VendorDepthCeiling,
        role: CutPass,
        evidence: SampleEvidence,
        confidence: Confidence,
    },
    /// Operator ruling 2026-12-07 (option A): the machine force budget sets
    /// the depth of the group's cut (`RigidityProfile::force_budget_of` is
    /// `Ok`), so the vendor row depth does not judge it. The row is
    /// `NoNumber(ForceBudgetSetsTheDepth)`; joins no criterion.
    ForceBudgetCut,
    /// No number: no simulation, no vendor row, or a row that prints no
    /// depth. Joins no criterion (module doc).
    Unmodeled { reason: UnmodeledReason },
}

impl VendorDepthVerdict {
    /// The state of the verdict.
    #[must_use]
    pub fn state(&self) -> LoadState {
        match self {
            Self::Within { .. } | Self::ForceBudgetCut => LoadState::Within,
            Self::Exceeds { .. } => LoadState::Exceeds,
            Self::Unmodeled { .. } => LoadState::Unmodeled,
        }
    }

    /// True on `Exceeds`.
    #[must_use]
    pub fn is_exceeded(&self) -> bool {
        matches!(self, Self::Exceeds { .. })
    }

    /// True when the gate judged a depth (`Within` or `Exceeds`): the row
    /// joins the criteria only then (module doc).
    #[must_use]
    pub fn is_judged(&self) -> bool {
        match self {
            Self::Within { .. } | Self::Exceeds { .. } => true,
            Self::ForceBudgetCut | Self::Unmodeled { .. } => false,
        }
    }

    /// F197: `SimulationRequired` becomes `StaleSimulation`.
    pub fn mark_stale(&mut self) {
        match self {
            Self::Unmodeled { reason } => {
                if matches!(reason, UnmodeledReason::SimulationRequired) {
                    *reason = UnmodeledReason::StaleSimulation;
                }
            }
            Self::Within { .. } | Self::Exceeds { .. } | Self::ForceBudgetCut => {}
        }
    }

    /// **The plain sentence of the verdict**, for the row detail and the
    /// finding. Every number is formatted from the verdict. Empty with no
    /// number.
    #[must_use]
    pub fn sentence(&self) -> String {
        match self {
            Self::Exceeds {
                peak_mm,
                ceiling,
                role: CutPass::Finish,
                ..
            } => format!(
                "Finishing pass cuts {peak_mm:.2} mm deep (vendor depth ceiling {:.2} mm): \
                 it meets stock an earlier pass left. Check the pass before it",
                ceiling.cap_mm
            ),
            Self::Exceeds {
                peak_mm,
                ceiling,
                role: CutPass::Removal,
                ..
            } => format!(
                "The cut reaches {peak_mm:.2} mm deep, past the {:.2} mm depth that the \
                 vendor row prints for this tool",
                ceiling.cap_mm
            ),
            Self::Within {
                peak_mm, ceiling, ..
            } => format!(
                "The deepest cut is {peak_mm:.2} mm, inside the {:.2} mm depth that the \
                 vendor row prints for this tool",
                ceiling.cap_mm
            ),
            Self::ForceBudgetCut | Self::Unmodeled { .. } => String::new(),
        }
    }

    /// The row clauses of the verdict (the sentence), for
    /// `limits::rows_of_verdict`.
    #[must_use]
    pub fn detail_clauses(&self) -> Vec<String> {
        let s = self.sentence();
        if s.is_empty() { Vec::new() } else { vec![s] }
    }

    fn confidence(&self) -> Option<&Confidence> {
        match self {
            Self::Within { confidence, .. } | Self::Exceeds { confidence, .. } => Some(confidence),
            Self::ForceBudgetCut | Self::Unmodeled { .. } => None,
        }
    }

    fn unmodeled_reason(&self) -> Option<&UnmodeledReason> {
        match self {
            Self::Unmodeled { reason } => Some(reason),
            Self::Within { .. } | Self::Exceeds { .. } | Self::ForceBudgetCut => None,
        }
    }

    /// The generic row. The bound is the printed ceiling, and the source
    /// carries the row, so a renderer formats the cap and its provenance
    /// from one value.
    #[must_use]
    pub fn as_criterion_status(&self) -> CriterionStatus<'_> {
        let (state, peak, evidence, ceiling, role) = match self {
            Self::Within {
                peak_mm,
                ceiling,
                role,
                evidence,
                ..
            } => (
                LoadState::Within,
                Some(*peak_mm),
                Some(evidence),
                Some(ceiling),
                Some(*role),
            ),
            Self::Exceeds {
                peak_mm,
                ceiling,
                role,
                evidence,
                ..
            } => (
                LoadState::Exceeds,
                Some(*peak_mm),
                Some(evidence),
                Some(ceiling),
                Some(*role),
            ),
            // A `Within` with no bound: `limits::of_criterion` gives it
            // `NoNumber(ForceBudgetSetsTheDepth)`.
            Self::ForceBudgetCut => (LoadState::Within, None, None, None, None),
            Self::Unmodeled { .. } => (LoadState::Unmodeled, None, None, None, None),
        };
        CriterionStatus {
            group: None,
            kind: CriterionKind::VendorDepth,
            state,
            confidence: self.confidence(),
            unmodeled_reason: self.unmodeled_reason(),
            sample_range: evidence
                .map(|e| e.sample_range.clone())
                .filter(|r| !r.is_empty()),
            population: evidence.and_then(|e| e.population),
            deepest: None,
            display_peak: peak,
            unit: CriterionKind::VendorDepth.unit(),
            bound: ceiling.map(|c| c.cap_mm),
            bound_source: ceiling.map(|c| BoundSource::VendorDepth {
                cap_mm: c.cap_mm,
                row: c.row.clone(),
                key_diameter_mm: c.key_diameter_mm,
            }),
            exceeded: match (state, role) {
                (LoadState::Exceeds, Some(CutPass::Finish)) => {
                    Some(ExceededCriterion::vendor_depth_finishing())
                }
                (LoadState::Exceeds, Some(CutPass::Removal) | None) => {
                    Some(ExceededCriterion::vendor_depth())
                }
                (LoadState::Within | LoadState::Unmodeled, _) => None,
            },
        }
    }
}

/// The verdict of one group: the deepest removing sample against the
/// depth ceiling of the vendor row (the one driver,
/// `groups::judge_by_group`).
pub(super) fn judge(
    ctx: &super::ToolpathLoadContext<'_>,
    env: &super::GateEnv<'_>,
    population: super::groups::GroupPopulation<'_>,
) -> VendorDepthVerdict {
    // Operator ruling 2026-12-07 (option A): the gate judges only a cut that
    // has no force-budget depth (a finish pass, row `P28-02`). The role
    // words the verdict.
    let role = match env.machine.map(|m| {
        m.rigidity
            .force_budget_of(ctx.group_facts(population.group))
    }) {
        // EXEMPT(VD-ForceBudget)
        Some(Ok(_)) => return VendorDepthVerdict::ForceBudgetCut,
        Some(Err(crate::limits::NoDepthLimit::FinishPass)) => CutPass::Finish,
        Some(Err(crate::limits::NoDepthLimit::DrillCycle)) => CutPass::Removal,
        None => {
            return VendorDepthVerdict::Unmodeled {
                reason: UnmodeledReason::NotImplemented(
                    "no machine profile reached the load evaluator".to_owned(),
                ),
            };
        }
    };
    let Some(trace) = env.sim_trace else {
        return VendorDepthVerdict::Unmodeled {
            reason: UnmodeledReason::SimulationRequired,
        };
    };
    let tool = ctx.tool();
    // The row of the chip gate, at the same key (`chipload::matched_chip_envelope`).
    let key_mm = crate::feeds::geometry::lut_key_diameter_for_cutter(
        tool,
        population.toolpath.row_key_depth_mm,
    );
    let Some(row) =
        super::chipload::matched_chip_envelope(tool, ctx.material(), ctx.chip_row_key(), key_mm)
    else {
        return VendorDepthVerdict::Unmodeled {
            reason: UnmodeledReason::NoVendorData,
        };
    };
    let Some(cap_mm) = crate::feeds::cutter_constraints::vendor_ap_ceiling_mm(&row, tool) else {
        return VendorDepthVerdict::Unmodeled {
            reason: UnmodeledReason::NotImplemented(format!(
                "the vendor row {} prints no depth ceiling",
                row.observation_id
            )),
        };
    };
    let ceiling = VendorDepthCeiling {
        cap_mm,
        row: row.observation_id.clone(),
        key_diameter_mm: crate::feeds::geometry::lut_key_diameter_for_cutter(tool, 0.0),
    };
    let offered = population.toolpath.toolpath_samples;
    let mut contributing = 0_usize;
    let mut deepest: Option<(usize, f64)> = None;
    for &(i, s) in population.samples {
        if !super::depth::is_depth_sample(s) {
            continue;
        }
        contributing += 1;
        if deepest.is_none_or(|(_, d)| s.axial_engagement_mm > d) {
            deepest = Some((i, s.axial_engagement_mm));
        }
    }
    let gate_population = GatePopulation::new(contributing, offered, PopulationUnit::Samples);
    let peak_mm = deepest.map_or(0.0, |(_, d)| d);
    let exceeds = deepest.is_some()
        && super::boundary::exceeds_high(
            peak_mm,
            cap_mm,
            super::depth::DEXEL_DEPTH_RESOLUTION_MM / cap_mm,
        );
    let statistic = if exceeds {
        ChiploadStatistic::PeakHigh
    } else {
        ChiploadStatistic::PeakInRange
    };
    let spans = ctx.spans().map(super::locality::SpanLookup::new);
    let evidence = match deepest {
        Some((idx, _)) => SampleEvidence::at_with_stat(idx, statistic).with_locality(
            trace
                .samples
                .get(idx)
                .and_then(|s| super::locality::classify_sample_locality(s, spans.as_ref())),
        ),
        None => SampleEvidence::empty(),
    }
    .with_population(gate_population);
    let confidence = if row.is_extrapolated {
        Confidence::Approximate(format!(
            "the vendor row {} is scaled from another size or hardness",
            row.observation_id
        ))
    } else {
        Confidence::Validated
    };
    if exceeds {
        tracing::warn!(
            verdict = "Exceeds",
            peak_mm,
            cap_mm,
            "vendor depth gate Exceeds: the measured depth is past the printed depth"
        );
        VendorDepthVerdict::Exceeds {
            peak_mm,
            ceiling,
            role,
            evidence,
            confidence,
        }
    } else {
        VendorDepthVerdict::Within {
            peak_mm,
            ceiling,
            role,
            evidence,
            confidence,
        }
    }
}
