//! F189 (tech-debt review 2026-10-19): the Warnings tab reads every triage
//! bucket.
//!
//! The triage class was a choice of `Vec`, and the tab read `safety` and
//! `actions` only. The capped advisories reached the verdict line and no
//! row. Each finding now carries its `TriageClass`, the tab walks
//! `SimulationTriage::findings` and matches the class in one exhaustive
//! match (`triage_row_role`), and the badge counts by class.
//!
//! Row 64 (cut safety review 2026-12-23): one finding is one row. The tab
//! drew the counted findings and then each triage entry, so the islands of
//! one rough had two rows and the badge said a smaller number than the list.
//! `warning_rows` is the one join. Falsifier: `holder_of` answers `None`.
#![expect(clippy::indexing_slicing, reason = "test: a missing row ends the test")]

use rs_cam_core::diagnostics::{
    Category, Confidence, Diagnostic, DiagnosticEvidence, DiagnosticId, DiagnosticState, Scope,
    Severity, Source, ids,
};
use rs_cam_core::ids::{SetupId, ToolpathId};
use rs_cam_core::session::{
    OpReport, OpVerdict, RunState, VerdictCounts, VerdictFinding, VerdictFindings, VerdictReport,
};
use rs_cam_core::stock::sim_triage::{
    Bounded, DedupKey, Finding, SimulationTriage, TriageClass, WorstEvidence,
};
use rs_cam_viz::ui::components::{Role, TabBadge};
use rs_cam_viz::ui::sim_diagnostics::{
    WarningRow, WarningRowKind, badge_of, triage_row_role, warning_rows,
};

fn finding(class: TriageClass, id: &str, message: &str) -> Finding {
    Finding {
        class,
        dedup_key: DedupKey {
            id: DiagnosticId::from(id),
            toolpath_id: Some(ToolpathId::from_raw(1)),
            setup_id: None,
            region: None,
            semantic_item_id: None,
            bucket: [0, 0, 0],
            group: None,
        },
        diagnostic: Diagnostic {
            id: DiagnosticId::from(id),
            scope: Scope::Toolpath {
                id: ToolpathId::from_raw(1),
            },
            category: Category::Efficiency,
            severity: Severity::Hint,
            confidence: Confidence::Approximate,
            state: DiagnosticState::Current,
            source: Source::Simulation,
            face: rs_cam_core::diagnostics::presentation::face(id),
            anchor: rs_cam_core::diagnostics::presentation::anchor(id),
            message: message.to_owned(),
            evidence: None,
            fix: None,
            supersedes: vec![],
            group: None,
            suppressed_diagnostics: vec![],
        },
        occurrences: 1,
        worst: WorstEvidence::default(),
    }
}

fn one_of_each() -> SimulationTriage {
    SimulationTriage {
        safety: vec![finding(
            TriageClass::Safety,
            ids::PROJECT_RAPID_COLLISION,
            "rapid",
        )],
        actions: vec![finding(
            TriageClass::Action,
            ids::PROJECT_GENERATED_EMPTY,
            "empty",
        )],
        advisories: Bounded {
            items: vec![finding(
                TriageClass::Advisory,
                ids::PROJECT_AIR_CUT_HIGH,
                "air",
            )],
            truncated: false,
            total_matching: 1,
        },
        ..SimulationTriage::default()
    }
}

#[test]
fn the_warnings_rows_show_every_class_f189() {
    let triage = one_of_each();
    let rows: Vec<(Role, &str)> = triage
        .findings()
        .map(|f| (triage_row_role(f.class), f.diagnostic.message.as_str()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (Role::Danger, "rapid"),
            (Role::Caution, "empty"),
            (Role::Info, "air"),
        ],
        "the tab must list safety, then actions, then the advisories"
    );
}

/// S1C: the badge counts the counted findings to act on of the one verdict
/// report (`counts.to_act_on`), not the triage classes. `badge_of` is the
/// one map from that count to the badge; the S1C sentry drives the count on
/// a real project.
#[test]
fn the_badge_counts_the_findings_to_act_on_f189() {
    assert_eq!(
        badge_of(2),
        Some(TabBadge::Count(2, Role::Danger)),
        "the badge counts what to act on"
    );
    assert_eq!(badge_of(0), None);
}

/// The verdict report of one op with a current result and the findings
/// `(id, op, setup)`, each with the short face of its id and no triage text.
fn report_of(findings: &[(&str, Option<usize>, Option<usize>)]) -> VerdictReport {
    let to_act_on: Vec<VerdictFinding> = findings
        .iter()
        .map(|&(id, op, setup)| VerdictFinding {
            id: DiagnosticId::from(id),
            op: op.map(ToolpathId::from_raw),
            setup: setup.map(SetupId::from_raw),
            danger: ids::warn_danger(id),
            severity: Severity::Caution,
            face: rs_cam_core::diagnostics::presentation::face(id),
            detail: format!("the detail of {id}"),
        })
        .collect();
    let count = to_act_on.len();
    VerdictReport {
        project: OpVerdict::ActOn,
        ops: vec![OpReport {
            id: ToolpathId::from_raw(1),
            name: "Back rough".to_owned(),
            verdict: OpVerdict::ActOn,
            run: RunState::Done,
            to_act_on: count,
            notes: 0,
            cause: None,
        }],
        findings: VerdictFindings {
            to_act_on,
            notes: vec![],
        },
        counts: VerdictCounts {
            to_act_on: count,
            ..VerdictCounts::default()
        },
    }
}

fn act_on(rows: &[WarningRow]) -> Vec<&WarningRow> {
    rows.iter()
        .filter(|row| row.kind == WarningRowKind::ToActOn)
        .collect()
}

/// Row 64: a job with islands, a link cut, a plunge load and thin wood. The
/// badge count is the count of the rows; each row has the triage text and
/// its jump.
#[test]
fn one_finding_is_one_row_row64() {
    let own = [
        (
            ids::PROJECT_ROUGH_LEAVES_ISLANDS,
            "90 island(s), 21.7 mm",
            7,
        ),
        (ids::PROJECT_LINK_CUTS_STOCK, "a link cuts 3.1 mm", 12),
        (ids::PROJECT_PLUNGE_CLASS_LOAD, "a plunge at 2x", 31),
    ];
    let thin = ids::PROJECT_THIN_WOOD_STAYS;
    let mut actions: Vec<Finding> = own
        .iter()
        .map(|&(id, message, move_index)| {
            let mut f = finding(TriageClass::Action, id, message);
            f.worst.move_index = move_index;
            f
        })
        .collect();
    // Two setups with thin wood: two findings.
    for setup in [0, 1] {
        let mut f = finding(TriageClass::Action, thin, &format!("7.4 mm tall, {setup}"));
        f.dedup_key.toolpath_id = None;
        f.dedup_key.setup_id = Some(SetupId::from_raw(setup));
        actions.push(f);
    }
    let triage = SimulationTriage {
        actions,
        ..SimulationTriage::default()
    };
    let mut findings: Vec<_> = own.iter().map(|&(id, _, _)| (id, Some(1), None)).collect();
    findings.push((thin, None, Some(0)));
    findings.push((thin, None, Some(1)));
    let report = report_of(&findings);

    let rows = warning_rows(&report, &triage);
    assert_eq!(
        rows.len(),
        report.counts.to_act_on,
        "one row each: {rows:#?}"
    );
    assert_eq!(act_on(&rows).len(), report.counts.to_act_on);
    for (row, (id, message, move_index)) in rows.iter().zip(own) {
        assert_eq!(row.text, format!("Back rough: {message}"), "{id}");
        assert_eq!(row.target, Some((ToolpathId::from_raw(1), move_index)));
        assert!(
            row.hover.contains(&format!("the detail of {id}")),
            "{row:?}"
        );
    }
    assert_eq!(rows[3].text, "7.4 mm tall, 0");
    assert_eq!(rows[4].text, "7.4 mm tall, 1");
}

/// Row 64: a finding with more than one triage entry is one row to act on,
/// and each entry stays a place below it with its own jump. The jump of a
/// collision is its local move, not its move of the whole run.
#[test]
fn each_place_of_a_finding_stays_under_its_one_row_row64() {
    let rapid = ids::PROJECT_RAPID_COLLISION;
    let hit = |local_move: usize| {
        let mut f = finding(TriageClass::Safety, rapid, &format!("hit at {local_move}"));
        f.diagnostic.evidence = Some(DiagnosticEvidence::Move {
            toolpath_id: ToolpathId::from_raw(1),
            move_index: local_move,
            position: None,
        });
        f.worst.move_index = 1000 + local_move;
        f
    };
    let triage = SimulationTriage {
        safety: vec![hit(4), hit(9)],
        ..one_of_each()
    };
    // The finding of the op, and the finding of the project with no op.
    for op in [Some(1), None] {
        let rows = warning_rows(&report_of(&[(rapid, op, None)]), &triage);
        assert_eq!(act_on(&rows).len(), 1, "{rows:#?}");
        let places: Vec<_> = rows
            .iter()
            .filter(|row| row.kind == WarningRowKind::Place)
            .map(|row| (row.text.as_str(), row.target.map(|(_, at)| at)))
            .collect();
        assert_eq!(places, [("hit at 4", Some(4)), ("hit at 9", Some(9))]);
        // The entries that no counted finding holds stay, each with its class.
        let rest: Vec<_> = rows.iter().skip(3).map(|row| row.kind).collect();
        assert_eq!(
            rest,
            [
                WarningRowKind::Triage(TriageClass::Action),
                WarningRowKind::Triage(TriageClass::Advisory)
            ]
        );
    }
}

/// Row 64: a finding with no triage entry keeps its face and its detail.
#[test]
fn a_finding_with_no_triage_entry_keeps_its_face_row64() {
    let id = ids::EXPORT_FEED_ABOVE_STATED;
    let rows = warning_rows(
        &report_of(&[(id, Some(1), None)]),
        &SimulationTriage::default(),
    );
    let face = rs_cam_core::diagnostics::presentation::face(id);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].text, format!("Back rough: {face}"));
    assert_eq!(rows[0].hover, format!("the detail of {id}"));
    assert_eq!(rows[0].target, None);
}
