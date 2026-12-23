//! Adapter: [`ToolpathLoadVerdict`] → [`Diagnostic`] list.
//!
//! Maps the sim-backed load gates (chipload / power / deflection /
//! depth of cut) and
//! the drill-specific gates (chip welding / peck adequacy / plunge
//! feed) into the unified schema. Sets `state` correctly:
//!
//! - `Current` — the gate has a `Within` or `Exceeds` verdict
//! - `NeedsSimulation` — `Unmodeled::SimulationRequired` /
//!   `Unmodeled::ArcEngagementNotCaptured` /
//!   `Unmodeled::AllSamplesAirCutOrRapid`
//! - `StaleEvidence` — `Unmodeled::StaleSimulation`
//! - `NotApplicable` — `Unmodeled::NotApplicableForOp` *only* when the
//!   gate is a drill-cycle's milling gate paired with valid drill_gates
//!   (everything else stays `NeedsSimulation`)
//!
//! The chipload / power / deflection diagnostics declare
//! `supersedes` over the heuristic pre-sim hint family so the reducer
//! drops those once verified evidence lands.

use crate::diagnostics::evidence::EvidenceLocality;
use crate::diagnostics::{
    Category, Confidence, Diagnostic, DiagnosticEvidence, DiagnosticId, DiagnosticState, Scope,
    Severity, Source, ids,
};
use crate::ids::ToolpathId;
use crate::tool_load::drill_gates::{DrillGateOutcome, DrillGateSeverity, DrillGatesVerdict};
use crate::tool_load::verdict::{
    ChipBoundsSource, ChiploadVerdict, Confidence as VerdictConfidence, DeflectionVerdict,
    DepthVerdict, PowerVerdict, ToolpathLoadVerdict, UnmodeledReason,
};

/// Translate one toolpath's load verdict into diagnostic rows.
///
/// Empty when every gate is `Unmodeled::NotApplicableForOp` *and* the
/// drill_gates surface is present — PR-1 already established that
/// pattern as "drill ops only see drill gates."
pub fn diagnostics_from_load_verdict(verdict: &ToolpathLoadVerdict) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let scope = Scope::Toolpath {
        id: verdict.toolpath_id,
    };

    // For drill ops with a drill_gates surface, milling gates that
    // report NotApplicableForOp are dropped silently. Mirrors PR-1's
    // `any_unmodeled` change.
    let suppress_milling_na = verdict.drill_gates.is_some() && all_milling_not_applicable(verdict);

    if !suppress_milling_na {
        if let Some(d) = chipload_to_diagnostic(
            verdict.toolpath_id,
            &verdict.chipload,
            verdict.feed_explanation.as_deref(),
        ) {
            out.push(d);
        }
        // T1.5 (census P-10) — the only same-unit comparison the pipeline
        // can make, and the only one nothing surfaced.
        if let Some(d) = commanded_above_band_to_diagnostic(
            verdict.toolpath_id,
            verdict.feed_explanation.as_deref(),
        ) {
            out.push(d);
        }
        if let Some(d) = power_to_diagnostic(verdict.toolpath_id, &verdict.power) {
            out.push(d);
        }
        if let Some(d) = deflection_to_diagnostic(verdict.toolpath_id, &verdict.deflection) {
            out.push(d);
        }
        // Feeds matrix R2 (2026-09-23), EVIDENCE 5.1-15: before R2 a
        // depth `Exceeds` showed in the load report and the criterion
        // rows but not in this list, so the surfaces disagreed.
        if let Some(d) = depth_to_diagnostic(verdict.toolpath_id, &verdict.depth) {
            out.push(d);
        }
        if let Some(d) = vendor_depth_to_diagnostic(verdict.toolpath_id, &verdict.vendor_depth) {
            out.push(d);
        }
    }

    if let Some(drill) = verdict.drill_gates.as_ref() {
        // The toolpath identity rides on `scope`; drill diagnostics
        // carry no per-sample evidence to attribute (R-7).
        out.extend(drill_gates_to_diagnostics(drill, &scope));
    }

    if let Some(split) = verdict.material_split.as_deref() {
        out.extend(material_split_to_diagnostics(verdict.toolpath_id, split));
    }

    out.extend(group_diagnostics(verdict));

    out
}

/// P29-6 6d: the groups other than the headline, through the same per-gate
/// converters with the group named in the message. Ruling Q5: only a group
/// that `Exceeds` a bound gives a diagnostic; a group that is `Within`, has
/// no number or no sample gives none (the MCP report holds every cell).
fn group_diagnostics(verdict: &ToolpathLoadVerdict) -> Vec<Diagnostic> {
    use crate::tool_load::GroupCell;
    let tp_id = verdict.toolpath_id;
    let groups = &verdict.groups;
    let mut out = Vec::new();
    for group in crate::limits::CutGroup::ALL {
        let mut rows: Vec<(usize, Diagnostic)> = Vec::new();
        if let GroupCell::Judged {
            samples,
            verdict: v,
        } = groups.chipload.get(group)
            && v.is_exceeded()
            && let Some(d) = chipload_to_diagnostic(tp_id, v, None)
        {
            rows.push((*samples, d));
        }
        if let GroupCell::Judged {
            samples,
            verdict: v,
        } = groups.power.get(group)
            && v.is_exceeded()
            && let Some(d) = power_to_diagnostic(tp_id, v)
        {
            rows.push((*samples, d));
        }
        if let GroupCell::Judged {
            samples,
            verdict: v,
        } = groups.deflection.get(group)
            && v.is_exceeded()
            && let Some(d) = deflection_to_diagnostic(tp_id, v)
        {
            rows.push((*samples, d));
        }
        if let GroupCell::Judged {
            samples,
            verdict: v,
        } = groups.depth.get(group)
            && v.is_exceeded()
            && let Some(d) = depth_to_diagnostic(tp_id, v)
        {
            rows.push((*samples, d));
        }
        if let GroupCell::Judged {
            samples,
            verdict: v,
        } = groups.vendor_depth.get(group)
            && v.is_exceeded()
            && let Some(d) = vendor_depth_to_diagnostic(tp_id, v)
        {
            rows.push((*samples, d));
        }
        for (samples, mut d) in rows {
            d.message = format!(
                "{} group ({samples} samples that remove material): {}",
                group.label(),
                d.message
            );
            // The face is what the list draws: it names the group too.
            d.face = format!("{} group: {}", group.label(), d.face);
            d.group = Some(group);
            out.push(d);
        }
    }
    out
}

/// S6 (stock changes, "cut as"): the own-material verdicts, through the
/// same per-gate converters with the material named in the message, and
/// one finding per not-judged material.
fn material_split_to_diagnostics(
    tp_id: ToolpathId,
    split: &crate::tool_load::MaterialSplit,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for own in &split.own {
        let rows = [
            chipload_to_diagnostic(tp_id, &own.chipload, None),
            power_to_diagnostic(tp_id, &own.power),
            deflection_to_diagnostic(tp_id, &own.deflection),
            depth_to_diagnostic(tp_id, &own.depth),
        ];
        for mut d in rows.into_iter().flatten() {
            d.message = format!(
                "{} ({} samples, own material): {}",
                own.material, own.samples, d.message
            );
            out.push(d);
        }
    }
    for count in &split.not_judged {
        out.push(Diagnostic {
            id: DiagnosticId::from(ids::LOAD_MATERIAL_NOT_JUDGED),
            scope: Scope::Toolpath { id: tp_id },
            category: Category::State,
            severity: Severity::Info,
            confidence: Confidence::Static,
            state: DiagnosticState::Current,
            source: Source::ToolLoad,
            face: crate::diagnostics::presentation::face(ids::LOAD_MATERIAL_NOT_JUDGED),
            anchor: crate::diagnostics::presentation::anchor(ids::LOAD_MATERIAL_NOT_JUDGED),
            message: count.label(),
            evidence: None,
            fix: None,
            supersedes: Vec::new(),
            group: None,
            suppressed_diagnostics: vec![],
        });
    }
    out
}

fn all_milling_not_applicable(v: &ToolpathLoadVerdict) -> bool {
    is_not_applicable(v.chipload.unmodeled_reason())
        && is_not_applicable(v.power.unmodeled_reason())
        && is_not_applicable(v.deflection.unmodeled_reason())
}

fn is_not_applicable(reason: Option<&UnmodeledReason>) -> bool {
    matches!(reason, Some(UnmodeledReason::NotApplicableForOp(_)))
}

// ── chipload ────────────────────────────────────────────────────────

/// T1.2 — the qualifier every chipload message needs before it quotes a
/// number: which statistic, in which unit, and what separates it from
/// the commanded value an operator actually set.
///
/// Pre-T1.2 the messages said "Chipload ... mm/tooth", which named
/// neither the statistic nor the unit and read as if it were the same
/// quantity as the commanded feed-per-tooth. At the time it was not: it
/// was an arc-mean CHIP thickness renormalised to the matched row's
/// nominal arc and evaluated at the kinematically-predicted feed, and on
/// the live 2026-07-30 operation those two multipliers accounted for a
/// 97× difference with nothing on screen mentioning either.
///
/// Since the 2026-08-06 unit conversion it **is** the same quantity as
/// the commanded feed-per-tooth, evaluated at the achieved feed
/// (`tool_load::chipload`'s header). The qualifier stays, and stays
/// mandatory: it now discloses the one remaining multiplier, which is
/// the kinematic throttle — the fact the verdict document calls
/// operator-actionable. An operator reading "0.0092 mm/tooth, Within"
/// beside a commanded 0.0714 is being told something real, and the
/// clause is where it gets told.
///
/// Empty when no explanation is available, so the message degrades to
/// its old shape rather than asserting something unmeasured.
fn observed_qualifier(explanation: Option<&crate::feeds::FeedExplanation>) -> String {
    match explanation {
        Some(e) => format!(
            " [{}, {}; commanded {:.4} mm/tooth advance, {}]",
            e.gate.statistic.label(),
            e.gate.unit(),
            e.commanded.feed_per_tooth_mm,
            e.multiplier_clause(),
        ),
        None => String::new(),
    }
}

/// T1.6 — row provenance on EVERY verdict, not only extrapolated ones.
///
/// Pre-T1.6 a row scaled 0.99× and a row scaled 0.38× both reported as
/// `vendor_lut`, and a `semi_finish` row winning a `finish` query was
/// invisible. Both are reported here; neither changes a verdict.
fn row_provenance_clause(explanation: Option<&crate::feeds::FeedExplanation>) -> String {
    let Some(e) = explanation else {
        return String::new();
    };
    let mut parts = vec![format!("row {}", e.band.observation_id)];
    if e.band.is_scaled() {
        parts.push(format!(
            "scaled ×{:.4} diameter × ×{:.4} hardness from Ø{:.3} mm",
            e.band.diameter_scale, e.band.hardness_scale, e.band.row_diameter_mm
        ));
    }
    // A3 decision 5: a row that a G3 family rule carries states the rule
    // in place of a role substitution.
    if let Some(home) = e.band.family_transferred_from {
        parts.push(format!(
            "filed as {}/{} and carried to this pass by the G3 family rule ({})",
            home.label(),
            e.band.row_pass_role.label(),
            crate::feeds::extrapolation::FAMILY_RULE_TEXT
        ));
    } else if e.band.pass_role_substituted() {
        parts.push(format!(
            "pass role {:?} substituted for the requested {:?}",
            e.band.row_pass_role, e.band.queried_pass_role
        ));
    }
    format!(" ({})", parts.join("; "))
}

/// T1.5 (census P-10) — the commanded peak chip against the matched
/// band's maximum.
///
/// P11b2: both sides are a PEAK chip. The commanded peak chip is the
/// commanded feed per tooth over the median radial chip-thinning lift of
/// the measured cut (`CommandedStage::peak_chip_mm`; 1 on a finish pass), so
/// Suggest's own thinned recipe does not trip it. Before P11b2 it compared
/// the advance, which Suggest lifts above the band on a light stepover.
/// `narrate.rs:426` computed the left-hand side and printed it beside
/// nothing; the right-hand side sat on the verdict.
///
/// Severity `Info` per the standing B6 ruling: this reports a COMMANDED
/// value against an AUTHORED band. It observes nothing about the cut, so
/// it must not compete with the sim-backed gates for operator attention.
fn commanded_above_band_to_diagnostic(
    tp_id: ToolpathId,
    explanation: Option<&crate::feeds::FeedExplanation>,
) -> Option<Diagnostic> {
    let e = explanation?;
    let ratio = e.commanded_over_band_max()?;
    // P11b2: Suggest's own recipe lands ON the band max (the peak chip is
    // the band chip); the shared boundary contract (G-CHIP-ULP) keeps a
    // multiply/divide ulp from raising the alarm there.
    if !crate::tool_load::boundary::exceeds_high(
        e.commanded.peak_chip_mm,
        e.band.max_mm_per_tooth,
        0.0,
    ) {
        return None;
    }
    Some(Diagnostic {
        id: DiagnosticId::from(ids::LOAD_CHIPLOAD_COMMANDED_ABOVE_BAND),
        scope: Scope::Toolpath { id: tp_id },
        category: Category::ToolLoad,
        severity: Severity::Info,
        // The band's own provenance decides how much this is worth:
        // an extrapolated or point-preset row is a weaker yardstick.
        confidence: chipload_confidence(&e.band.bounds_source),
        state: DiagnosticState::Current,
        source: Source::ToolLoad,
        face: crate::diagnostics::presentation::face(ids::LOAD_CHIPLOAD_COMMANDED_ABOVE_BAND),
        anchor: crate::diagnostics::presentation::anchor(ids::LOAD_CHIPLOAD_COMMANDED_ABOVE_BAND),
        message: format!(
            "The set peak chip {:.4} mm (feed per tooth {:.4} mm over the \
             chip-thinning lift \u{00D7}{:.3} of the commanded cut) is {ratio:.1} \
             \u{00D7} the vendor maximum of {:.4} mm/tooth{}",
            e.commanded.peak_chip_mm,
            e.commanded.feed_per_tooth_mm,
            e.commanded.thinning_lift,
            e.band.max_mm_per_tooth,
            row_provenance_clause(explanation),
        ),
        evidence: Some(DiagnosticEvidence::LutCitation {
            row_id: e.band.bounds_source.row_id().to_owned(),
            min: e.band.min_mm_per_tooth,
            max: Some(e.band.max_mm_per_tooth),
            observed: e.commanded.peak_chip_mm,
            unit: "mm/tooth".to_owned(),
            extrapolated: e.band.is_extrapolated,
        }),
        fix: None,
        // Deliberately supersedes nothing: this is a commanded-vs-authored
        // report and must not silence a sim-backed gate.
        supersedes: vec![],
        group: None,
        suppressed_diagnostics: vec![],
    })
}

fn chipload_to_diagnostic(
    tp_id: ToolpathId,
    v: &ChiploadVerdict,
    explanation: Option<&crate::feeds::FeedExplanation>,
) -> Option<Diagnostic> {
    match v {
        ChiploadVerdict::Within {
            approach_to_max,
            burn_advisory,
            ..
        } => {
            // Emit only when there's something to say — Within rows
            // carry no severity headline, but a Current diagnostic is
            // needed so the supersession reducer can silence the
            // pre-sim heuristics.
            //
            // H4 (wave 15) — the `Within` arm is NOT always a pass.
            // F3.3 routes a genuine low-side trip here whenever the burn
            // floor's provenance is too weak to refuse on
            // (`ChipBoundsSource::low_side_is_advisory`): the verdict
            // stays `Within` by design, but it carries a `burn_advisory`
            // saying the median chip thickness sat BELOW the floor.
            // This arm used to ignore that field entirely and render
            // "Chipload within band (0.0007 mm/tooth)" beside evidence
            // reading `min 0.00458` — a message its own citation
            // contradicts on its face. The live validation of 2026-07-30
            // filed exactly that as CONCERN 1, and could not tell it from
            // a real pass.
            //
            // The VERDICT is deliberately unchanged (that is F3.3's
            // ruling, and re-litigating it is not a reporting job), as is
            // the id — `LOAD_CHIPLOAD_WITHIN` is what the supersession
            // reducer keys on to silence the pre-sim heuristics — and so
            // is the `Info` severity, because raising it would move badge
            // counts, which is a product decision and not this wave's.
            // What changes is that the message and the citation now say
            // what happened.
            let citation_metric = burn_advisory.as_deref().unwrap_or(approach_to_max);
            // T1.2 — name the statistic, name the unit, and name the two
            // multipliers that separate this number from the commanded
            // one. See `observed_qualifier` for why a bare "Chipload
            // ... mm/tooth" was actively misleading.
            let qualifier = observed_qualifier(explanation);
            let provenance = row_provenance_clause(explanation);
            let vacuity = vacuity_clause(&approach_to_max.evidence);
            let message = match burn_advisory.as_deref() {
                // A2: for a point row the reference is "the printed
                // point" (`ChipBounds::burn_reference_mm`); the bounds
                // carry no minimum.
                Some(advisory) => format!(
                    "The peak chip {:.4} mm is BELOW the {:.4} mm/tooth {}. The \
                     tool can rub. The check does not refuse it, because the limit comes \
                     from {} (advisory only){qualifier}{provenance}",
                    advisory.observed_mm_per_tooth,
                    advisory.bounds.burn_reference_mm().unwrap_or(f64::NAN),
                    advisory.bounds.burn_reference_label(),
                    advisory.bounds.source.row_id(),
                ),
                None => format!(
                    "Peak chip within the vendor range ({:.4} mm){qualifier}{provenance}",
                    approach_to_max.observed_mm_per_tooth
                ),
            };
            let message = format!("{message}{vacuity}");
            Some(Diagnostic {
                id: DiagnosticId::from(ids::LOAD_CHIPLOAD_WITHIN),
                scope: Scope::Toolpath { id: tp_id },
                category: Category::ToolLoad,
                severity: Severity::Info,
                confidence: chipload_confidence(&approach_to_max.bounds.source),
                state: DiagnosticState::Current,
                source: Source::ToolLoad,
                face: crate::diagnostics::presentation::face(ids::LOAD_CHIPLOAD_WITHIN),
                anchor: crate::diagnostics::presentation::anchor(ids::LOAD_CHIPLOAD_WITHIN),
                message,
                evidence: Some(DiagnosticEvidence::LutCitation {
                    // Was hard-coded `"vendor_lut"`, which named a
                    // calibrated row even when the bounds were derived.
                    row_id: citation_metric.bounds.source.row_id().to_owned(),
                    min: citation_metric.bounds.min_mm_per_tooth,
                    max: Some(citation_metric.bounds.max_mm_per_tooth),
                    observed: citation_metric.observed_mm_per_tooth,
                    unit: "mm/tooth".to_owned(),
                    extrapolated: matches!(
                        citation_metric.bounds.source,
                        ChipBoundsSource::VendorLutExtrapolated
                    ),
                }),
                fix: None,
                supersedes: chipload_supersedes(),
                group: None,
                suppressed_diagnostics: vec![],
            })
        }
        ChiploadVerdict::Exceeds {
            side,
            triggering,
            confidence,
        } => {
            let (id_str, (msg_prefix, risk)) = match side {
                crate::tool_load::verdict::ChipSide::Low => (
                    ids::LOAD_CHIPLOAD_LOW,
                    ("Peak chip too low", "The tool can rub and burn the wood."),
                ),
                crate::tool_load::verdict::ChipSide::High => (
                    ids::LOAD_CHIPLOAD_HIGH,
                    ("Peak chip too high", "The tool can break."),
                ),
            };
            // T1.2 — same qualifier on the trip arm as on the Within
            // arm; an `Exceeds` message that hides its stage is worse
            // than a `Within` one, because it prompts an action.
            let qualifier = observed_qualifier(explanation);
            let provenance = row_provenance_clause(explanation);
            Some(Diagnostic {
                id: DiagnosticId::from(id_str),
                scope: Scope::Toolpath { id: tp_id },
                category: Category::ToolLoad,
                severity: Severity::Caution,
                confidence: confidence_to_kind(confidence),
                state: DiagnosticState::Current,
                source: Source::ToolLoad,
                face: crate::diagnostics::presentation::face(id_str),
                anchor: crate::diagnostics::presentation::anchor(id_str),
                message: format!(
                    "{msg_prefix} ({:.4} mm). {risk}{qualifier}{provenance}{}",
                    triggering.observed_mm_per_tooth,
                    vacuity_clause(&triggering.evidence)
                ),
                evidence: Some(DiagnosticEvidence::SampleRange {
                    toolpath_id: tp_id,
                    sample_start: triggering.evidence.sample_range.start,
                    sample_end: triggering.evidence.sample_range.end,
                    observed: triggering.observed_mm_per_tooth,
                    threshold: match side {
                        crate::tool_load::verdict::ChipSide::Low => {
                            triggering.bounds.min_mm_per_tooth
                        }
                        crate::tool_load::verdict::ChipSide::High => {
                            Some(triggering.bounds.max_mm_per_tooth)
                        }
                    },
                    unit: "mm/tooth".to_owned(),
                    locality: triggering
                        .evidence
                        .locality
                        .clone()
                        .map(EvidenceLocality::new)
                        .unwrap_or_default(),
                }),
                fix: None,
                supersedes: chipload_supersedes(),
                group: None,
                suppressed_diagnostics: vec![],
            })
        }
        // Extrapolation P1 decision 6: an abstention has its own id, never
        // a `*.within` id (the depth gate's rule, FM6). It keeps the
        // chipload supersedes list; the reducer is state-gated, and an
        // abstention is never `Current`.
        ChiploadVerdict::Unmodeled { reason } => unmodeled_to_diagnostic(
            tp_id,
            ids::LOAD_CHIPLOAD_UNMODELED,
            "Chipload",
            reason,
            chipload_supersedes,
        ),
    }
}

/// **X-VAC** — the one vacuity clause, appended to every gate message
/// this adapter emits.
///
/// The 2026-08-05 measurement was that a gate handed an empty population
/// returns `Within` and reads, on every surface, exactly like a measured
/// clean cut. This adapter is the construction site four of those
/// surfaces share (CLI `project` report, GUI diagnostics panel, MCP
/// `get_diagnostics`, narration's diagnostic list), so the clause is
/// written once here and the wording cannot drift between them.
///
/// Report-tier: severity, id, state and the verdict itself are all
/// unchanged — `LOAD_CHIPLOAD_WITHIN` is what the supersession reducer
/// keys on, and raising severity would move badge counts. What changes
/// is that the message now says the pass rests on nothing.
fn vacuity_clause(evidence: &crate::tool_load::verdict::SampleEvidence) -> String {
    evidence
        .population
        .map(crate::tool_load::verdict::GatePopulation::vacuity_clause)
        .unwrap_or_default()
}

fn chipload_supersedes() -> Vec<DiagnosticId> {
    vec![
        DiagnosticId::from(ids::FEEDS_FEED_VS_LUT_HIGH),
        DiagnosticId::from(ids::FEEDS_FEED_VS_LUT_LOW),
        DiagnosticId::from(ids::FEEDS_STEPOVER_VS_LUT),
    ]
}

fn chipload_confidence(src: &ChipBoundsSource) -> Confidence {
    match src {
        ChipBoundsSource::VendorLut => Confidence::Verified,
        // F3.3 weak-provenance sources — same demotion as extrapolated.
        ChipBoundsSource::VendorLutExtrapolated
        | ChipBoundsSource::VendorLutPointPreset
        | ChipBoundsSource::VendorLutMissingAe => Confidence::Approximate,
    }
}

// ── power ───────────────────────────────────────────────────────────

fn power_to_diagnostic(tp_id: ToolpathId, v: &PowerVerdict) -> Option<Diagnostic> {
    match v {
        PowerVerdict::Within {
            peak_kw,
            available_kw,
            evidence,
            confidence,
            ..
        } => Some(Diagnostic {
            id: DiagnosticId::from(ids::LOAD_POWER_WITHIN),
            scope: Scope::Toolpath { id: tp_id },
            category: Category::ToolLoad,
            severity: Severity::Info,
            confidence: confidence_to_kind(confidence),
            state: DiagnosticState::Current,
            source: Source::ToolLoad,
            face: crate::diagnostics::presentation::face(ids::LOAD_POWER_WITHIN),
            anchor: crate::diagnostics::presentation::anchor(ids::LOAD_POWER_WITHIN),
            message: format!(
                "Power within budget ({:.2}/{:.2} kW peak){}",
                peak_kw,
                available_kw,
                vacuity_clause(evidence)
            ),
            evidence: Some(DiagnosticEvidence::SampleRange {
                toolpath_id: tp_id,
                sample_start: evidence.sample_range.start,
                sample_end: evidence.sample_range.end,
                observed: *peak_kw,
                threshold: Some(*available_kw),
                unit: "kW".to_owned(),
                locality: evidence
                    .locality
                    .clone()
                    .map(EvidenceLocality::new)
                    .unwrap_or_default(),
            }),
            fix: None,
            supersedes: vec![],
            group: None,
            suppressed_diagnostics: vec![],
        }),
        PowerVerdict::Exceeds {
            peak_kw,
            available_kw,
            evidence,
            confidence,
            ..
        } => Some(Diagnostic {
            id: DiagnosticId::from(ids::LOAD_POWER_EXCEEDS),
            scope: Scope::Toolpath { id: tp_id },
            category: Category::ToolLoad,
            severity: Severity::Caution,
            confidence: confidence_to_kind(confidence),
            state: DiagnosticState::Current,
            source: Source::ToolLoad,
            face: crate::diagnostics::presentation::face(ids::LOAD_POWER_EXCEEDS),
            anchor: crate::diagnostics::presentation::anchor(ids::LOAD_POWER_EXCEEDS),
            message: format!(
                "Spindle power exceeded: {:.2} kW peak > {:.2} kW available{}",
                peak_kw,
                available_kw,
                vacuity_clause(evidence)
            ),
            evidence: Some(DiagnosticEvidence::SampleRange {
                toolpath_id: tp_id,
                sample_start: evidence.sample_range.start,
                sample_end: evidence.sample_range.end,
                observed: *peak_kw,
                threshold: Some(*available_kw),
                unit: "kW".to_owned(),
                locality: evidence
                    .locality
                    .clone()
                    .map(EvidenceLocality::new)
                    .unwrap_or_default(),
            }),
            fix: None,
            supersedes: vec![],
            group: None,
            suppressed_diagnostics: vec![],
        }),
        PowerVerdict::Unmodeled { reason } => {
            unmodeled_to_diagnostic(tp_id, ids::LOAD_POWER_UNMODELED, "Power", reason, Vec::new)
        }
    }
}

// ── deflection ──────────────────────────────────────────────────────

fn deflection_to_diagnostic(tp_id: ToolpathId, v: &DeflectionVerdict) -> Option<Diagnostic> {
    match v {
        DeflectionVerdict::Within {
            peak_mm,
            bounds,
            evidence,
            confidence,
            ..
        } => Some(Diagnostic {
            id: DiagnosticId::from(ids::LOAD_DEFLECTION_WITHIN),
            scope: Scope::Toolpath { id: tp_id },
            category: Category::ToolLoad,
            severity: Severity::Info,
            confidence: confidence_to_kind(confidence),
            state: DiagnosticState::Current,
            source: Source::ToolLoad,
            face: crate::diagnostics::presentation::face(ids::LOAD_DEFLECTION_WITHIN),
            anchor: crate::diagnostics::presentation::anchor(ids::LOAD_DEFLECTION_WITHIN),
            message: format!(
                "Tip deflection within limit ({:.0} µm / {:.0} µm){}",
                peak_mm * 1000.0,
                bounds.exceeds_mm * 1000.0,
                vacuity_clause(evidence)
            ),
            evidence: Some(DiagnosticEvidence::SampleRange {
                toolpath_id: tp_id,
                sample_start: evidence.sample_range.start,
                sample_end: evidence.sample_range.end,
                observed: *peak_mm,
                threshold: Some(bounds.exceeds_mm),
                unit: "mm".to_owned(),
                locality: evidence
                    .locality
                    .clone()
                    .map(EvidenceLocality::new)
                    .unwrap_or_default(),
            }),
            fix: None,
            supersedes: deflection_supersedes(),
            group: None,
            suppressed_diagnostics: vec![],
        }),
        DeflectionVerdict::Exceeds {
            peak_mm,
            bounds,
            evidence,
            confidence,
        } => Some(Diagnostic {
            id: DiagnosticId::from(ids::LOAD_DEFLECTION_EXCEEDS),
            scope: Scope::Toolpath { id: tp_id },
            category: Category::ToolLoad,
            severity: Severity::Critical,
            confidence: confidence_to_kind(confidence),
            state: DiagnosticState::Current,
            source: Source::ToolLoad,
            face: crate::diagnostics::presentation::face(ids::LOAD_DEFLECTION_EXCEEDS),
            anchor: crate::diagnostics::presentation::anchor(ids::LOAD_DEFLECTION_EXCEEDS),
            message: format!(
                "Tip deflection exceeds limit: {:.0} µm > {:.0} µm{}",
                peak_mm * 1000.0,
                bounds.exceeds_mm * 1000.0,
                vacuity_clause(evidence)
            ),
            evidence: Some(DiagnosticEvidence::SampleRange {
                toolpath_id: tp_id,
                sample_start: evidence.sample_range.start,
                sample_end: evidence.sample_range.end,
                observed: *peak_mm,
                threshold: Some(bounds.exceeds_mm),
                unit: "mm".to_owned(),
                locality: evidence
                    .locality
                    .clone()
                    .map(EvidenceLocality::new)
                    .unwrap_or_default(),
            }),
            fix: None,
            supersedes: deflection_supersedes(),
            group: None,
            suppressed_diagnostics: vec![],
        }),
        DeflectionVerdict::Unmodeled { reason } => unmodeled_to_diagnostic(
            tp_id,
            ids::LOAD_DEFLECTION_UNMODELED,
            "Deflection",
            reason,
            deflection_supersedes,
        ),
    }
}

// ── depth of cut ────────────────────────────────────────────────────

/// The depth row. Feeds matrix R2 (2026-09-23).
///
/// - `Within` → `load.depth.within`, Info.
/// - `Exceeds` → `load.depth.exceeds`, Caution. The cap is the machine
///   force budget, which never refuses an export, so the severity is the power
///   gate's `Caution`, not the deflection gate's `Critical`.
/// - `Reported` → `load.depth.reported`, Info, with no threshold: a
///   finishing pass that cuts on one side has no axial cap. A slot or a
///   groove reads the force budget (P29-5, ruling R3).
/// - `Unmodeled` → `load.depth.unmodeled`, never a `*.within` id
///   (EVIDENCE 5.1-14).
///
/// No `supersedes`: `feeds.depth_beyond_published_table` is the depth
/// ladder, a different quantity from this measured peak.
fn depth_to_diagnostic(tp_id: ToolpathId, v: &DepthVerdict) -> Option<Diagnostic> {
    let row = |id: &str,
               severity: Severity,
               confidence: &VerdictConfidence,
               message: String,
               evidence: &crate::tool_load::verdict::SampleEvidence,
               peak_mm: f64,
               threshold: Option<f64>| Diagnostic {
        id: DiagnosticId::from(id),
        scope: Scope::Toolpath { id: tp_id },
        category: Category::ToolLoad,
        severity,
        confidence: confidence_to_kind(confidence),
        state: DiagnosticState::Current,
        source: Source::ToolLoad,
        face: crate::diagnostics::presentation::face(id),
        anchor: crate::diagnostics::presentation::anchor(id),
        message,
        evidence: Some(DiagnosticEvidence::SampleRange {
            toolpath_id: tp_id,
            sample_start: evidence.sample_range.start,
            sample_end: evidence.sample_range.end,
            observed: peak_mm,
            threshold,
            unit: "mm".to_owned(),
            locality: evidence
                .locality
                .clone()
                .map(EvidenceLocality::new)
                .unwrap_or_default(),
        }),
        fix: None,
        supersedes: vec![],
        group: None,
        suppressed_diagnostics: vec![],
    };
    match v {
        DepthVerdict::Within {
            peak_mm,
            bound,
            evidence,
            confidence,
        } => Some(row(
            ids::LOAD_DEPTH_WITHIN,
            Severity::Info,
            confidence,
            format!(
                "Depth of cut within the machine depth limit for this tool ({:.3} mm of \
                 {:.3} mm){}",
                peak_mm,
                bound.cap_mm(),
                vacuity_clause(evidence)
            ),
            evidence,
            *peak_mm,
            Some(bound.cap_mm()),
        )),
        DepthVerdict::Exceeds {
            peak_mm,
            bound,
            evidence,
            confidence,
        } => Some(row(
            ids::LOAD_DEPTH_EXCEEDS,
            Severity::Caution,
            confidence,
            match bound {
                // P13c (O1): the force-budget depth.
                crate::machine::RigidityDepthCap::ForceBudget {
                    budget_n,
                    ae_mm,
                    fz_mm,
                    ..
                } => format!(
                    "Depth of cut {:.3} mm is more than the force-budget depth of {:.3} mm \
                     (peak cutting force at width {:.2} mm and {:.4} mm/tooth meets the \
                     machine budget {:.1} N). The budget stands in for an unmeasured frame \
                     and does not stop the export{}",
                    peak_mm,
                    bound.cap_mm(),
                    ae_mm,
                    fz_mm,
                    budget_n,
                    vacuity_clause(evidence)
                ),
            },
            evidence,
            *peak_mm,
            Some(bound.cap_mm()),
        )),
        DepthVerdict::Reported {
            peak_mm,
            evidence,
            confidence,
        } => Some(row(
            ids::LOAD_DEPTH_REPORTED,
            Severity::Info,
            confidence,
            format!(
                "Depth of cut peaks at {:.3} mm. A finishing pass that cuts on one \
                 side has no depth limit: the deflection check limits it{}",
                peak_mm,
                vacuity_clause(evidence)
            ),
            evidence,
            *peak_mm,
            None,
        )),
        DepthVerdict::Unmodeled { reason } => unmodeled_to_diagnostic(
            tp_id,
            ids::LOAD_DEPTH_UNMODELED,
            "Depth of cut",
            reason,
            Vec::new,
        ),
    }
}

// ── vendor row depth ────────────────────────────────────────────────

/// The vendor row depth (the finish depth gap, 2026-12-07).
///
/// - `Within` → `load.vendor_depth.within`, Info.
/// - `Exceeds` → `load.vendor_depth.exceeds`. The bound is printed, so the
///   export warns. On a finish pass (`CutPass::Finish`) the severity is
///   `Critical`, the deflection gate's: the pass met stock an earlier pass
///   left, and a finishing tool slots through it. On every other pass it is
///   `Caution`, the force-budget depth's.
/// - `Unmodeled` → no finding: the row shows the reason on every surface,
///   and it is no operator prompt (`tool_load::vendor_depth`).
fn vendor_depth_to_diagnostic(
    tp_id: ToolpathId,
    v: &crate::tool_load::vendor_depth::VendorDepthVerdict,
) -> Option<Diagnostic> {
    use crate::tool_load::vendor_depth::{CutPass, VendorDepthVerdict};
    let (id, severity, peak_mm, ceiling, evidence, confidence, face) = match v {
        VendorDepthVerdict::Within {
            peak_mm,
            ceiling,
            evidence,
            confidence,
            ..
        } => (
            ids::LOAD_VENDOR_DEPTH_WITHIN,
            Severity::Info,
            *peak_mm,
            ceiling,
            evidence,
            confidence,
            None,
        ),
        VendorDepthVerdict::Exceeds {
            peak_mm,
            ceiling,
            role,
            evidence,
            confidence,
        } => (
            ids::LOAD_VENDOR_DEPTH_EXCEEDS,
            match role {
                CutPass::Finish => Severity::Critical,
                CutPass::Removal => Severity::Caution,
            },
            *peak_mm,
            ceiling,
            evidence,
            confidence,
            match role {
                CutPass::Finish => Some(format!(
                    "Finish cuts {peak_mm:.2} mm deep: stock left upstream"
                )),
                CutPass::Removal => None,
            },
        ),
        VendorDepthVerdict::ForceBudgetCut | VendorDepthVerdict::Unmodeled { .. } => return None,
    };
    let face = face.unwrap_or_else(|| crate::diagnostics::presentation::face(id));
    Some(Diagnostic {
        id: DiagnosticId::from(id),
        scope: Scope::Toolpath { id: tp_id },
        category: Category::ToolLoad,
        severity,
        confidence: confidence_to_kind(confidence),
        state: DiagnosticState::Current,
        source: Source::ToolLoad,
        face,
        anchor: crate::diagnostics::presentation::anchor(id),
        message: format!(
            "{} (vendor row {}){}",
            v.sentence(),
            ceiling.row,
            vacuity_clause(evidence)
        ),
        evidence: Some(DiagnosticEvidence::SampleRange {
            toolpath_id: tp_id,
            sample_start: evidence.sample_range.start,
            sample_end: evidence.sample_range.end,
            observed: peak_mm,
            threshold: Some(ceiling.cap_mm),
            unit: "mm".to_owned(),
            locality: evidence
                .locality
                .clone()
                .map(EvidenceLocality::new)
                .unwrap_or_default(),
        }),
        fix: None,
        supersedes: vec![],
        group: None,
        suppressed_diagnostics: vec![],
    })
}

fn deflection_supersedes() -> Vec<DiagnosticId> {
    vec![DiagnosticId::from(ids::FEEDS_DPP_VS_LUT)]
}

// ── drill gates ─────────────────────────────────────────────────────

fn drill_gates_to_diagnostics(drill: &DrillGatesVerdict, scope: &Scope) -> Vec<Diagnostic> {
    vec![
        drill_gate_to_diagnostic(
            (ids::DRILL_CHIP_WELDING, ids::DRILL_CHIP_WELDING_WITHIN),
            "Chip welding (D/d)",
            &drill.chip_welding,
            scope.clone(),
            "ratio",
            drill.worst_hole_id,
            drill.population,
        ),
        drill_gate_to_diagnostic(
            (ids::DRILL_PECK_ADEQUACY, ids::DRILL_PECK_ADEQUACY_WITHIN),
            "Peck adequacy (peck/D)",
            &drill.peck_adequacy,
            scope.clone(),
            "ratio",
            drill.worst_hole_id,
            drill.population,
        ),
        drill_gate_to_diagnostic(
            (ids::DRILL_PLUNGE_FEED, ids::DRILL_PLUNGE_FEED_WITHIN),
            "Plunge feed envelope",
            &drill.plunge_feed,
            scope.clone(),
            "mm/min per mm Ø",
            // Hole-independent by construction (`feed / diameter`) —
            // attributing it to a hole would be a second fabrication.
            None,
            // The POPULATION still applies: this gate judges the feed a
            // drill op runs at, and an op with no hole of positive depth
            // runs at it nowhere (X-VAC).
            drill.population,
        ),
    ]
}

/// Render the band a `Within` reading sits in, when it adds anything
/// the headline number does not already say.
fn band_suffix(lo: Option<f64>, hi: Option<f64>, threshold: f64) -> String {
    match (lo, hi) {
        // Two-sided (plunge feed): the full envelope is the useful
        // context, and `threshold` is only the nearer edge of it.
        (Some(lo), Some(hi)) => format!("; band {lo:.2}–{hi:.2}"),
        // One-sided-up with the ceiling already in the headline.
        (None, Some(hi)) if (hi - threshold).abs() < 1e-9 => String::new(),
        (None, Some(hi)) => format!("; band up to {hi:.2}"),
        (Some(lo), None) => format!("; band from {lo:.2}"),
        (None, None) => String::new(),
    }
}

/// R-1 — word the relation the outcome actually describes.
///
/// One `Exceeds` variant carries three distinct relations, and the
/// shipped message asserted the same one for all three:
///
/// - *below the floor* (plunge feed, `Elevated`) — shipped as
///   `Plunge feed envelope exceeds: 16.67 vs 50.00`, where the number
///   is the genuinely violated bound but the verb points the wrong way;
/// - *inside the advisory band, below the ceiling* (chip welding,
///   `Elevated`) — shipped as `Chip welding (D/d) exceeds: 7.33 vs
///   8.00`, at `Severity::Caution`, about a value **below** the bound
///   it was said to exceed. Nothing was violated;
/// - *above the ceiling* (`Critical`) — the only case the shipped
///   wording was right about.
///
/// The relation is recoverable without new state: compare `observed`
/// against `threshold`. Below it, this is either a floor violation
/// (there is a lower band edge, so the bound is a floor) or an
/// approach to a ceiling.
fn drill_exceedance_message(
    label: &str,
    observed: f64,
    threshold: f64,
    severity: DrillGateSeverity,
    envelope_lo: Option<f64>,
    envelope_hi: Option<f64>,
    unit: &str,
) -> String {
    if observed >= threshold {
        // Genuine upward exceedance — the bound was crossed.
        return format!("{label} exceeds: {observed:.2} vs {threshold:.2} {unit}");
    }
    // `observed < threshold`. If the outcome names a band below the
    // observation's bound, the bound being reported is a FLOOR and the
    // reading fell under it.
    let below_a_floor = envelope_lo.is_some_and(|lo| observed < lo);
    if below_a_floor {
        let ceiling = envelope_hi
            .map(|hi| format!(", envelope {threshold:.2}–{hi:.2}"))
            .unwrap_or_default();
        return format!("{label} below minimum: {observed:.2} vs {threshold:.2} {unit}{ceiling}");
    }
    // Advisory band: approaching the bound, not over it. Name the band
    // it entered so the reader can see how much room is left.
    let entered = envelope_lo
        .map(|lo| format!(" (advisory band from {lo:.2})"))
        .unwrap_or_default();
    let verb = match severity {
        DrillGateSeverity::Elevated => "approaching",
        // Defensive: a Critical below its own bound is not a shape this
        // gate produces. Say what is true rather than inventing a
        // violation.
        DrillGateSeverity::Critical => "under review against",
    };
    format!("{label} {verb} limit: {observed:.2} of {threshold:.2} {unit}{entered}")
}

/// The first pair is the id of the finding, and the id when the gate is
/// inside its bound.
fn drill_gate_to_diagnostic(
    (id, within_id): (&str, &str),
    label: &str,
    outcome: &DrillGateOutcome,
    scope: Scope,
    unit: &str,
    worst_hole_id: Option<usize>,
    population: Option<crate::tool_load::verdict::GatePopulation>,
) -> Diagnostic {
    // R-7: drill gates are closed-form ratios over config + material.
    // The honest evidence for one is the comparison itself, plus the
    // hole it is about when the verdict is depth-derived — never a
    // `SampleRange`, which asserts a location in the sample stream that
    // was not measured.
    let hole_clause = worst_hole_id
        .map(|h| format!(" [deepest hole #{}]", h + 1))
        .unwrap_or_default();
    // X-VAC — same clause, same wording, hole-counted instead of
    // sample-counted. `chip_welding_dtd` and `per_peck_max_dtd` both
    // read 0.0 on a hole set with no depth, which classifies `Low` and
    // renders as a comfortable pass.
    let vacuity = population
        .map(crate::tool_load::verdict::GatePopulation::vacuity_clause)
        .unwrap_or_default();
    match outcome {
        DrillGateOutcome::Within {
            observed,
            threshold,
            envelope_lo,
            envelope_hi,
        } => Diagnostic {
            id: DiagnosticId::from(within_id),
            scope,
            category: Category::ToolLoad,
            severity: Severity::Info,
            confidence: Confidence::Approximate,
            state: DiagnosticState::Current,
            source: Source::ToolLoad,
            face: crate::diagnostics::presentation::face(within_id),
            anchor: crate::diagnostics::presentation::anchor(within_id),
            message: format!(
                "{label} within ({observed:.2} of {threshold:.2}{}){vacuity}",
                band_suffix(*envelope_lo, *envelope_hi, *threshold)
            ),
            evidence: Some(DiagnosticEvidence::GeometryCompare {
                lhs_label: label.to_owned(),
                lhs_value: *observed,
                // R-3: name what this bound IS. For chip welding it is
                // the advisory boundary the verdict was decided at, not
                // the material threshold a band further out.
                rhs_label: "bound".to_owned(),
                rhs_value: *threshold,
                unit: unit.to_owned(),
            }),
            fix: None,
            supersedes: vec![],
            group: None,
            suppressed_diagnostics: vec![],
        },
        DrillGateOutcome::Exceeds {
            observed,
            threshold,
            severity,
            envelope_lo,
            envelope_hi,
        } => Diagnostic {
            id: DiagnosticId::from(id),
            scope,
            category: Category::ToolLoad,
            severity: match severity {
                DrillGateSeverity::Elevated => Severity::Caution,
                DrillGateSeverity::Critical => Severity::Critical,
            },
            confidence: Confidence::Approximate,
            state: DiagnosticState::Current,
            source: Source::ToolLoad,
            face: crate::diagnostics::presentation::face(id),
            anchor: crate::diagnostics::presentation::anchor(id),
            message: format!(
                "{}{hole_clause}{vacuity}",
                drill_exceedance_message(
                    label,
                    *observed,
                    *threshold,
                    *severity,
                    *envelope_lo,
                    *envelope_hi,
                    unit,
                )
            ),
            evidence: Some(DiagnosticEvidence::GeometryCompare {
                lhs_label: label.to_owned(),
                lhs_value: *observed,
                rhs_label: "bound".to_owned(),
                rhs_value: *threshold,
                unit: unit.to_owned(),
            }),
            fix: None,
            supersedes: vec![],
            group: None,
            suppressed_diagnostics: vec![],
        },
    }
}

// ── shared ──────────────────────────────────────────────────────────

fn confidence_to_kind(c: &VerdictConfidence) -> Confidence {
    match c {
        VerdictConfidence::Validated => Confidence::Verified,
        VerdictConfidence::Approximate(_) => Confidence::Approximate,
    }
}

fn unmodeled_to_diagnostic(
    tp_id: ToolpathId,
    id: &str,
    label: &str,
    reason: &UnmodeledReason,
    supersedes_fn: fn() -> Vec<DiagnosticId>,
) -> Option<Diagnostic> {
    // PR-7 polish: every Unmodeled reason gets a user-actionable
    // message rather than a flat "needs current simulation".
    let (state, msg) = match reason {
        UnmodeledReason::SimulationRequired => (
            DiagnosticState::NeedsSimulation,
            format!("{label}: run the simulation to check this"),
        ),
        UnmodeledReason::ArcEngagementNotCaptured => (
            DiagnosticState::NeedsSimulation,
            format!(
                "{label}: the simulation data does not show how the tool engages. Run the \
                 simulation again"
            ),
        ),
        UnmodeledReason::AllSamplesAirCutOrRapid => (
            DiagnosticState::NeedsSimulation,
            format!(
                "{label}: every sample cuts air or is a rapid move. Check the stock \
                 position and the depth"
            ),
        ),
        UnmodeledReason::StaleSimulation => (
            DiagnosticState::StaleEvidence,
            format!("{label}: the simulation is out of date. Run it again to check"),
        ),
        UnmodeledReason::NoVendorData => (
            DiagnosticState::NeedsSimulation,
            format!(
                "{label}: no vendor data matches this tool and material. Add vendor \
                 data to check this"
            ),
        ),
        UnmodeledReason::MaterialUnvalidated => (
            DiagnosticState::NeedsSimulation,
            format!(
                "{label}: the material has no measured cutting force. Set a material \
                 with measured data on the stock to check this"
            ),
        ),
        UnmodeledReason::CutterModeUnsupported(detail) => (
            DiagnosticState::NotApplicable,
            format!("{label}: this check does not support this tool ({detail})"),
        ),
        UnmodeledReason::NotImplemented(detail) => (
            DiagnosticState::NeedsSimulation,
            format!("{label}: this check is not available yet ({detail})"),
        ),
        UnmodeledReason::NotApplicableForOp(_) => return None,
    };
    // W1: the face names the gate and the one step that measures it.
    let face = match reason {
        UnmodeledReason::SimulationRequired | UnmodeledReason::ArcEngagementNotCaptured => {
            format!("{label} not simulated")
        }
        UnmodeledReason::StaleSimulation => format!("{label}: simulation out of date"),
        UnmodeledReason::NoVendorData => format!("{label}: no vendor data"),
        UnmodeledReason::MaterialUnvalidated => format!("{label}: material not modelled"),
        UnmodeledReason::AllSamplesAirCutOrRapid
        | UnmodeledReason::CutterModeUnsupported(_)
        | UnmodeledReason::NotImplemented(_)
        | UnmodeledReason::NotApplicableForOp(_) => crate::diagnostics::presentation::face(id),
    };
    let face = crate::diagnostics::presentation::face_or_default(id, face);
    Some(Diagnostic {
        id: DiagnosticId::from(id),
        scope: Scope::Toolpath { id: tp_id },
        category: Category::State,
        severity: Severity::Info,
        confidence: Confidence::Static,
        state,
        source: Source::ToolLoad,
        face,
        anchor: crate::diagnostics::presentation::anchor(id),
        message: msg,
        // No `supersedes` when the diagnostic is non-Current; the
        // reducer is state-gated. But we still attach the family so
        // the consumer can render a "would supersede" hint if needed.
        // Reducer ignores it because state != Current.
        evidence: None,
        fix: None,
        supersedes: supersedes_fn(),
        group: None,
        suppressed_diagnostics: vec![],
    })
}
