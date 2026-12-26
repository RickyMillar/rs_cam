//! Adapter: [`crate::session::ProjectDiagnostics`] → [`Diagnostic`]
//! list.
//!
//! Maps project-wide verdicts (collisions, plunge stress, air-cut
//! high, generated-empty) into the unified schema. The legacy
//! [`crate::session::VerdictSeverity`] ladder
//! (`Critical < Important < Polish`) maps cleanly to
//! [`Severity`]:
//!
//! - `Critical` (holder/rapid collision) → `Critical`
//! - `Important` (plunge stress, generated-empty) → `Caution`
//! - `Polish` (air-cut high, slow cycle) → `Hint`

use crate::diagnostics::{
    Category, Confidence, Diagnostic, DiagnosticEvidence, DiagnosticId, DiagnosticState, Scope,
    Severity, Source, ids,
};
use crate::session::{ProjectDiagnostics, Verdict, VerdictKind, VerdictSeverity};

pub fn diagnostics_from_project(diag: &ProjectDiagnostics) -> Vec<Diagnostic> {
    diag.verdicts.iter().map(verdict_to_diagnostic).collect()
}

/// One project verdict as a unified [`Diagnostic`]. The GUI toolpath panel
/// reads it for a finding it shows in its own footer (H2: the shoe gap).
#[must_use]
pub fn verdict_to_diagnostic(v: &Verdict) -> Diagnostic {
    let (id, category) = id_and_category_for(v.kind);
    let evidence = if v.offender_toolpath_ids.is_empty() {
        v.evidence
            .move_index
            .map(|move_index| DiagnosticEvidence::Move {
                // F004 (W13b): a project verdict names no toolpath, so this
                // evidence names the placeholder id 0, as it did before.
                toolpath_id: crate::ids::ToolpathId::placeholder(),
                move_index,
                position: None,
            })
    } else {
        Some(DiagnosticEvidence::Counts {
            count: v.evidence.count.unwrap_or(v.offender_toolpath_ids.len()),
            offender_toolpath_ids: v.offender_toolpath_ids.clone(),
        })
    };
    let scope = match v.offender_toolpath_ids.as_slice() {
        [only] => Scope::Toolpath { id: *only },
        _ => Scope::Project,
    };
    // The severity carries the class, so the detail drops the shouted
    // "ERROR: " / "WARNING: " prefix of the project report line.
    let headline = v
        .headline
        .strip_prefix("ERROR: ")
        .or_else(|| v.headline.strip_prefix("WARNING: "))
        .unwrap_or(&v.headline);
    let message = if v.fix_hint.is_empty() {
        headline.to_owned()
    } else {
        let stop = if headline.ends_with('.') { "" } else { "." };
        format!("{headline}{stop} {}", v.fix_hint)
    };
    Diagnostic {
        id: DiagnosticId::from(id),
        scope,
        category,
        severity: severity_from_legacy(v.severity),
        confidence: Confidence::Static,
        state: state_for(v.kind),
        source: Source::Simulation,
        face: crate::diagnostics::presentation::face(id),
        anchor: crate::diagnostics::presentation::anchor(id),
        message,
        evidence,
        fix: None,
        supersedes: vec![],
        group: None,
        suppressed_diagnostics: vec![],
    }
}

fn severity_from_legacy(s: VerdictSeverity) -> Severity {
    match s {
        VerdictSeverity::Critical => Severity::Critical,
        VerdictSeverity::Important => Severity::Caution,
        VerdictSeverity::Polish => Severity::Hint,
    }
}

fn id_and_category_for(kind: VerdictKind) -> (&'static str, Category) {
    match kind {
        VerdictKind::HolderCollision => (ids::PROJECT_HOLDER_COLLISION, Category::Safety),
        VerdictKind::ObstacleCollision => (ids::PROJECT_OBSTACLE_COLLISION, Category::Safety),
        VerdictKind::HolderCheckFailed => (ids::PROJECT_HOLDER_CHECK_FAILED, Category::Safety),
        VerdictKind::RapidCollision => (ids::PROJECT_RAPID_COLLISION, Category::Safety),
        VerdictKind::CoreContact => (ids::SAFETY_NON_CENTRE_CUTTING_DESCENT, Category::Safety),
        VerdictKind::FluteOverreach => (ids::TOOL_FLUTE_OVERREACH, Category::Safety),
        VerdictKind::PlungeStress => (ids::PROJECT_PLUNGE_STRESS, Category::Safety),
        VerdictKind::AirCut => (ids::PROJECT_AIR_CUT_HIGH, Category::Efficiency),
        VerdictKind::GeneratedEmpty => (ids::PROJECT_GENERATED_EMPTY, Category::State),
        VerdictKind::AlignmentPinsUnkeyed => {
            (ids::PROJECT_ALIGNMENT_PINS_UNKEYED, Category::Safety)
        }
        VerdictKind::PinHolesDrilledTwice => {
            (ids::PROJECT_PIN_HOLES_DRILLED_TWICE, Category::Safety)
        }
        VerdictKind::DowelHolesDisagree => (ids::PROJECT_DOWEL_HOLES_DISAGREE, Category::Safety),
        VerdictKind::PinWallThin => (ids::PROJECT_PIN_WALL_THIN, Category::Safety),
        VerdictKind::PinToolMismatch => (ids::PROJECT_PIN_TOOL_MISMATCH, Category::Safety),
        VerdictKind::ShoeGapTooLow => (ids::PROJECT_SHOE_GAP_TOO_LOW, Category::Safety),
        VerdictKind::MeasurabilityAbstained => {
            (ids::PROJECT_MEASURABILITY_ABSTAINED, Category::State)
        }
        VerdictKind::SimCellAboveHalfStepover => {
            (ids::PROJECT_SIM_CELL_ABOVE_HALF_STEPOVER, Category::State)
        }
        VerdictKind::RapidRimUndecided => (ids::PROJECT_RAPID_RIM_UNDECIDED, Category::State),
    }
}

/// Freshness state for a verdict kind.
///
/// Every verdict but one asserts something about the toolpath from current
/// evidence. `MeasurabilityAbstained` asserts the opposite — that the
/// evidence for a particular metric does not exist — so it takes
/// `NotApplicable`, the state that already means "not a warning"
/// (`diagnostics/mod.rs`). Checkpoint D Q2, 2026-08-04.
fn state_for(kind: VerdictKind) -> DiagnosticState {
    match kind {
        VerdictKind::MeasurabilityAbstained => DiagnosticState::NotApplicable,
        VerdictKind::HolderCollision
        | VerdictKind::HolderCheckFailed
        | VerdictKind::RapidCollision
        | VerdictKind::ObstacleCollision
        | VerdictKind::CoreContact
        | VerdictKind::FluteOverreach
        | VerdictKind::PlungeStress
        | VerdictKind::AirCut
        | VerdictKind::GeneratedEmpty
        | VerdictKind::AlignmentPinsUnkeyed
        | VerdictKind::PinHolesDrilledTwice
        | VerdictKind::DowelHolesDisagree
        | VerdictKind::PinWallThin
        | VerdictKind::PinToolMismatch
        | VerdictKind::ShoeGapTooLow
        | VerdictKind::SimCellAboveHalfStepover
        | VerdictKind::RapidRimUndecided => DiagnosticState::Current,
    }
}
