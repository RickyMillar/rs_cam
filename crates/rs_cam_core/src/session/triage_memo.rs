//! Rows 6a-3 and 6d (warnings stage S3): the memo behind
//! [`ProjectSession::triage_held`], the one simulation triage of the session.
//!
//! The Warnings tab, the per-op diagnostics and the export walk
//! (`Gate::CurrentFindings`) read one `Arc`. So the G-code header names what
//! the GUI shows, and one edit builds the triage one time. A build walks the
//! cut trace: about 82 ms on rivmap100 (0.77 M samples, 2026-12-29).
//!
//! The memo keeps the last triage and the inputs it read. The key holds each
//! input by value or by `Weak` identity, in the style of `load_report.rs`:
//!
//! - the load report, by [`LoadReportStamp`]: the kinematic rows, and with
//!   them the rows, the results, the tools, the material, the post and the
//!   machine;
//! - the trace of the caller, by `Weak` identity. It decides which evidence
//!   the build reads (see [`ProjectSession::triage_held`]);
//! - the session parts beside the report key ([`TriageSessionKey`]);
//! - the stored simulation ([`SimulationKey`]): the collisions, the
//!   boundaries, the cell, the thin wood and the rough coverage readings are
//!   parts of the stored run, and they change only with it;
//! - the number of stored holder checks (`holder_checks.rs`).
//!
//! The key is `O(toolpaths)` to build and compare. It reads no move and no
//! sample.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::stock::sim_triage::SimulationTriage;
use crate::stock::simulation_cut::SimulationCutTrace;
use crate::tool_load::ToolLoadReport;

use super::export_memo::{SimulationKey, stored_trace};
use super::load_report::same_allocation;
use super::{LoadReportStamp, ProjectEvidence, ProjectSession, TriageSessionKey};

/// Every input of one answer of [`ProjectSession::triage_held`].
struct TriageKey {
    report: LoadReportStamp,
    trace: Option<Weak<SimulationCutTrace>>,
    session: TriageSessionKey,
    simulation: SimulationKey,
    holder_check_stores: u64,
}

impl TriageKey {
    fn capture(
        session: &ProjectSession,
        trace: Option<&Arc<SimulationCutTrace>>,
        report: &Arc<ToolLoadReport>,
    ) -> Self {
        Self {
            report: LoadReportStamp::of(report),
            trace: trace.map(Arc::downgrade),
            session: TriageSessionKey::of(session),
            simulation: SimulationKey::of(session),
            holder_check_stores: session.holder_check_stores(),
        }
    }

    fn answers(
        &self,
        session: &ProjectSession,
        trace: Option<&Arc<SimulationCutTrace>>,
        report: &Arc<ToolLoadReport>,
    ) -> bool {
        let Self {
            report: key_report,
            trace: key_trace,
            session: key_session,
            simulation,
            holder_check_stores,
        } = self;
        key_report.answers(report)
            && same_allocation(key_trace.as_ref(), trace)
            && *simulation == SimulationKey::of(session)
            && *holder_check_stores == session.holder_check_stores()
            && key_session.matches(session)
    }
}

/// The stored triage and the key it answers.
struct Entry {
    key: TriageKey,
    triage: Arc<SimulationTriage>,
}

/// The session's simulation triage memo.
///
/// A clone of the session starts with an empty memo. The memo is derived
/// data, and a what-if copy diverges from its source at once.
#[derive(Default)]
pub(crate) struct TriageMemo {
    entry: Mutex<Option<Entry>>,
    /// How many times this session built a triage, in the memo or beside it.
    /// Read by the sentries through [`ProjectSession::triage_builds`].
    builds: AtomicU64,
}

impl TriageMemo {
    /// Each build door calls this, so a build beside the memo counts too.
    pub(in crate::session) fn count_build(&self) {
        self.builds.fetch_add(1, Ordering::Relaxed);
    }
}

impl Clone for TriageMemo {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl ProjectSession {
    /// **THE simulation triage, memoised.** The GUI, the per-op diagnostics
    /// ([`Self::diagnose_toolpath_with_evidence`]), [`Self::triage`] and the
    /// export walk read this one `Arc`.
    ///
    /// The triage reads the stored run only when `trace` is the trace of
    /// that run (the same `Arc`). With another trace, or with none, it reads
    /// empty evidence plus the holder checks
    /// ([`Self::holder_checks_with_stock`]): a view that did not adopt the
    /// stored run must not show its findings.
    ///
    /// Pass the `report` that [`Self::tool_load_report_for`] gives for the
    /// same `trace`. The memo keys on the identity of both.
    #[must_use]
    pub fn triage_held(
        &self,
        trace: Option<&Arc<SimulationCutTrace>>,
        report: &Arc<ToolLoadReport>,
    ) -> Arc<SimulationTriage> {
        let mut guard = match self.triage_memo.entry.lock() {
            Ok(guard) => guard,
            // The entry is written whole, after its build returns.
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(entry) = guard.as_ref()
            && entry.key.answers(self, trace, report)
        {
            return Arc::clone(&entry.triage);
        }
        let held = trace.is_some_and(|given| self.held_trace(given).is_some());
        let evidence = if held {
            self.session_evidence()
        } else {
            ProjectEvidence {
                holder_collisions: self.holder_checks_with_stock(),
                ..ProjectEvidence::default()
            }
        };
        let triage = Arc::new(self.simulation_triage_with_report(&evidence, report));
        *guard = Some(Entry {
            key: TriageKey::capture(self, trace, report),
            triage: Arc::clone(&triage),
        });
        triage
    }

    /// The trace of the stored run as its `Arc`, when `trace` is that trace.
    /// It compares the address, so a copy of the trace gives `None`.
    pub(in crate::session) fn held_trace(
        &self,
        trace: &SimulationCutTrace,
    ) -> Option<&Arc<SimulationCutTrace>> {
        stored_trace(self).filter(|held| std::ptr::eq(held.as_ref(), trace))
    }

    /// How many times this session built a triage. Each build door counts,
    /// so a surface that does not read [`Self::triage_held`] is visible
    /// here. A test reads it.
    pub fn triage_builds(&self) -> u64 {
        self.triage_memo.builds.load(Ordering::Relaxed)
    }
}
