//! Sentry: **a collision check that FAILED must never read as a clean one**
//! (G-COLFAIL, 2026-09-17).
//!
//! ## The defect this pins
//!
//! `run_project_command` runs a collision check per toolpath and inserts into
//! `collision_reports` only on success. The `Err(e)` arm logged a warning and
//! inserted nothing. Both readers then did `.unwrap_or(0)`, and the status
//! line read `if total_collisions > 0 { "error" } else { "ok" }`.
//!
//! So a toolpath whose collision check FAILED shipped:
//!
//! ```text
//! collision_count: 0, status: "ok"
//! ```
//!
//! A clean bill of health asserted with no evidence, in the CLI's only
//! machine-readable artifact, on the one question that can wreck a machine.
//!
//! ## Why a source scan, and why the PRODUCER
//!
//! The identical shape has been found and fixed twice already on this crate's
//! own CSV reader. Both fixes landed on a CONSUMER. The producer kept writing
//! the zero, so the next consumer inherited the defect.
//!
//! This sentry therefore watches the producer. It reads the source of
//! `project.rs` and asserts the shape that made the lie possible cannot come
//! back: the summary entry's collision count must stay an `Option`, and the
//! failed-check set must still be consulted where the status is decided.
//!
//! A behavioural test would be better. It needs a project fixture whose
//! collision check fails for a reason that is not `MissingGeometry`, and no
//! such fixture exists — `MissingGeometry` is the expected 2D case and is
//! handled separately. Until one exists, the structural guard is what can be
//! written honestly, and it says so here rather than pretending otherwise.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]

/// The producer's source, with line comments stripped. This file discusses the
/// defect by name, and a scan that reads a comment reports code that is absent.
fn producer_source() -> String {
    let raw = include_str!("../src/project.rs");
    raw.lines()
        .map(|line| match line.find("//") {
            Some(at) => &line[..at],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_summary_can_express_an_unchecked_toolpath_g_colfail() {
    let code = producer_source();

    assert!(
        code.contains("collision_count: Option<usize>"),
        "ToolpathSummaryEntry::collision_count is no longer an Option. A bare \
         count cannot say \"not checked\", so a failed check will report 0 \
         again — which is what this sentry exists to stop."
    );

    // The failed-check set must exist and must be consulted. Without the
    // second half the field could be `Option` and always `Some`.
    assert!(
        code.contains("collision_check_failed"),
        "the failed-check set is gone from project.rs"
    );
    assert!(
        code.contains("collision_check_failed.contains"),
        "nothing consults the failed-check set when deciding a toolpath's \
         status. The Option would then always be Some and the lie returns."
    );
}

#[test]
fn a_failed_check_is_not_rounded_to_ok_g_colfail() {
    let code = producer_source();

    // The old status expression. Its return is the lie: `else { "ok" }` on a
    // count that a failed check leaves at zero.
    assert!(
        !code.contains(r#"if total_collisions > 0 { "error" } else { "ok" }"#),
        "project.rs decides the per-toolpath status from a bare count again. \
         A failed check leaves that count at zero and the toolpath reads ok."
    );

    assert!(
        code.contains("collision_check_failed"),
        "the status decision no longer knows which checks failed"
    );
}

/// S1C S4 retarget: the verdict is core's `batch_verdict_report`, the one
/// report that the CLI, MCP and the GUI read. A failed check is a
/// `project.holder_check_failed` finding to act on, so the project verdict
/// is not clear.
#[test]
fn the_verdict_does_not_claim_ok_over_a_failed_check_g_colfail() {
    use rs_cam_core::session::{
        AdoptHolderCheckArgs, Command, HolderCheckOutcome, HolderCheckStamp, OpVerdict,
        ProjectSession,
    };

    let code = producer_source();
    // Row 6c, S2: the session holds the checks. The CLI stores its sweep one
    // time, before each reader, and hands no list to the verdict.
    let stores = code
        .find("session.run_holder_checks(")
        .expect("the CLI no longer stores its holder sweep in the session");
    for reader in [
        "session.holder_checks_with_stock()",
        "session.diagnostics()",
        "session.batch_verdict_report()",
        "session.triage()",
        "session.export_gcode_checked(",
    ] {
        let reads = code
            .find(reader)
            .unwrap_or_else(|| panic!("the CLI report no longer reads `{reader}`"));
        assert!(stores < reads, "`{reader}` comes before the holder sweep");
    }
    assert!(
        !code.contains("holder/shank collisions detected"),
        "the CLI holds its own verdict ladder again"
    );

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rs_cam_viz/tests/fixtures/stale_cards/face_and_rest_rough.toml");
    let mut session = ProjectSession::load(&path).expect("the fixture loads");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let _ = session
        .generate_toolpath(0, &cancel)
        .expect("the first op generates");
    let id = session
        .toolpath_configs()
        .first()
        .expect("the fixture holds an op")
        .id;

    let store = |session: &mut ProjectSession, outcome: HolderCheckOutcome| {
        let stamp = HolderCheckStamp::capture(session, id).expect("the op has a result");
        let _ = session
            .apply(Command::AdoptHolderCheck(AdoptHolderCheckArgs {
                toolpath: id,
                stamp: Box::new(stamp),
                outcome,
            }))
            .expect("a stamp taken now answers");
    };
    store(&mut session, HolderCheckOutcome::Failed);
    let failed = session.batch_verdict_report();
    assert_eq!(failed.project, OpVerdict::ActOn, "{}", failed.headline());
    assert!(
        failed
            .findings
            .to_act_on
            .iter()
            .any(|f| f.id.as_str() == "project.holder_check_failed"),
        "a failed check is a finding to act on: {}",
        failed.headline()
    );
    // Non-vacuity: with a measured clear check the finding is absent.
    store(
        &mut session,
        HolderCheckOutcome::Measured {
            workpiece: 0,
            obstacle: 0,
            stock_box: 0,
        },
    );
    let clear = session.batch_verdict_report();
    assert!(
        !clear
            .findings
            .to_act_on
            .iter()
            .any(|f| f.id.as_str() == "project.holder_check_failed"),
        "{}",
        clear.headline()
    );
}

#[test]
fn the_operator_line_says_not_checked_g_colfail() {
    // The machine-readable half is only half. A person reads the printed
    // summary, and it must not render an absent check as a number.
    let code = producer_source();
    assert!(
        code.contains("NOT CHECKED"),
        "the printed per-toolpath line no longer distinguishes an unchecked \
         collision result from a clean one"
    );
}
