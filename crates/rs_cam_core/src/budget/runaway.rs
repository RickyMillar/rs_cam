//! The runaway rule: the decision after a budget stop when the job does not
//! stop.
//!
//! The guard stops a job through the cancel flag. A job stops only when it
//! reads that flag. A loop in a third-party library (the 2026-11-23 defect:
//! the `i_overlay` contour walk under `geo`, report
//! `planning/memory_2026-11-23/REPORT.md`) never reads it, and the process
//! grows until the cgroup or the kernel OOM killer stops it.
//!
//! [`RunawayRule`] reads the probe readings that come after the stop. It
//! says [`RunawayVerdict::Runaway`] when the process stays over the limit
//! and keeps rising for [`RUNAWAY_GRACE`]. A reading that does not rise
//! ends the rise, so a job that reads the flag and stops allocating never
//! gets that verdict.
//!
//! The rule only decides. The surface chooses the action:
//! [`super::BudgetGuard::watch_with_runaway`] gives the verdict to a callback.
//! The CLI exits the process. The GUI does not use this door; its cgroup is
//! its outer net.

use std::time::Duration;

use super::StopReason;
use super::guard::PROBE_INTERVAL;

/// The time the readings must rise over the limit, with no reading that
/// does not rise, before the rule says [`RunawayVerdict::Runaway`].
///
/// The rule measures time, not a count of readings: the 2026-11-23 runs
/// read the probe every 143 ms to 256 ms, not every [`PROBE_INTERVAL`]
/// (100 ms). The watcher sleeps one interval after each read; the cause of
/// the rest of the period is not measured.
///
/// The derivation:
///
/// - Upper bound, 0.6 s. The task of the fix (report
///   `planning/memory_2026-11-23/REPORT.md`) states that the defect process
///   grew at 1.75 GB/s and went from the 14 GiB `--memory-limit` to the
///   16 GiB cgroup cap in about 0.6 s. (2 GiB at 1.75 GB/s gives 1.23 s; the
///   rule uses the smaller value.) The verdict comes at the first reading
///   after the grace, up to one read period later. The read periods after
///   a stop in the 2026-11-23/24 runs were 143 ms to 256 ms; the first
///   defect run read every 175 ms to 179 ms. So the grace must be at most
///   0.6 s - 179 ms = 421 ms for that run, and at most 344 ms for the
///   longest period seen.
/// - Lower bound, 233 ms. In the 2026-11-23 run "3 Front", depth per pass
///   5.532, `--memory-limit 4GiB`, the guard stopped a simulation. The job
///   read the flag; the readings rose for 233 ms (two readings), then fell
///   from 4.79 GB to 3.97 GB. In the run "1 Back" at 320 MiB no reading
///   rose after the stop.
///
/// The value is 4 x [`PROBE_INTERVAL`] = 400 ms: the first defect-run bound
/// in whole intervals, 1.7 times the measured lower bound. With the longest
/// period seen, the verdict comes at most 656 ms after the stop: over the
/// stated 0.6 s, about half of the computed 1.23 s. The defect run at
/// `--memory-limit 6GiB` with this rule (2026-11-24, a loaded machine,
/// periods of 248 ms to 256 ms) exited 633 ms after the stop, at 6.70 GiB,
/// with no cgroup kill.
pub const RUNAWAY_GRACE: Duration = PROBE_INTERVAL.saturating_mul(4);

/// What [`RunawayRule::observe`] decides for one reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunawayVerdict {
    /// The job can still stop by itself. Read the probe again.
    Wait,
    /// The process kept rising over the limit for the grace period.
    Runaway,
}

/// The runaway rule over the readings after one budget stop. See the module
/// doc. Each time is the time since the stop.
#[derive(Debug, Clone)]
pub struct RunawayRule {
    limit_bytes: u64,
    grace: Duration,
    /// The last reading, or the reading that stopped the job.
    last: u64,
    /// The time of `last`.
    last_at: Duration,
    /// The time of the reading before the first rise of the current rise.
    rise_from: Option<Duration>,
    /// The readings in sequence that rose over the limit.
    rises: u32,
}

impl RunawayRule {
    /// The rule after a stop at reading `at_stop` against `limit_bytes`,
    /// with the grace [`RUNAWAY_GRACE`].
    #[must_use]
    pub fn new(at_stop: u64, limit_bytes: u64) -> Self {
        Self::with_grace(at_stop, limit_bytes, RUNAWAY_GRACE)
    }

    /// The rule with a given grace. Tests use this.
    #[must_use]
    pub fn with_grace(at_stop: u64, limit_bytes: u64, grace: Duration) -> Self {
        Self {
            limit_bytes,
            grace,
            last: at_stop,
            last_at: Duration::ZERO,
            rise_from: None,
            rises: 0,
        }
    }

    /// The rule for a recorded stop reason, or `None` when the operator
    /// stopped the job (only a budget stop can run away).
    #[must_use]
    pub fn for_reason(reason: StopReason) -> Option<Self> {
        match reason {
            StopReason::OverBudget {
                need_bytes,
                limit_bytes,
            } => Some(Self::new(need_bytes, limit_bytes)),
            StopReason::User => None,
        }
    }

    /// The decision for the reading `used` at time `at` since the stop.
    /// `None` (the platform did not say) and a reading that does not rise
    /// over the limit end the rise.
    pub fn observe(&mut self, used: Option<u64>, at: Duration) -> RunawayVerdict {
        let Some(used) = used else {
            self.rise_from = None;
            self.rises = 0;
            return RunawayVerdict::Wait;
        };
        if used > self.limit_bytes && used > self.last {
            if self.rise_from.is_none() {
                self.rise_from = Some(self.last_at);
            }
            self.rises += 1;
        } else {
            self.rise_from = None;
            self.rises = 0;
        }
        self.last = used;
        self.last_at = at;
        match self.rise_from {
            Some(from) if at.saturating_sub(from) >= self.grace => RunawayVerdict::Runaway,
            Some(_) | None => RunawayVerdict::Wait,
        }
    }

    /// The last reading.
    #[must_use]
    pub fn last_bytes(&self) -> u64 {
        self.last
    }

    /// The limit of the stop.
    #[must_use]
    pub fn limit_bytes(&self) -> u64 {
        self.limit_bytes
    }

    /// The readings in sequence that rose over the limit.
    #[must_use]
    pub fn rises(&self) -> u32 {
        self.rises
    }
}

/// What a runaway callback gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunawayStop {
    /// The last reading of the probe, in bytes.
    pub used_bytes: u64,
    /// The limit, in bytes.
    pub limit_bytes: u64,
    /// The time from the start of the watch after the stop to the verdict.
    pub since_stop: Duration,
}

#[cfg(test)]
mod tests {
    //! The readings are arbitrary values on the two sides of the limit. They
    //! are not memory claims. The times are injected; no test sleeps.

    use std::time::Duration;

    use super::{RUNAWAY_GRACE, RunawayRule, RunawayVerdict};
    use crate::budget::StopReason;

    const LIMIT: u64 = 1_000;
    const STEP: Duration = Duration::from_millis(100);

    fn at(step: u32) -> Duration {
        STEP.saturating_mul(step)
    }

    #[test]
    fn a_rise_over_the_limit_for_the_grace_gives_a_runaway() {
        let mut rule = RunawayRule::new(LIMIT + 1, LIMIT);
        let mut step = 1;
        while at(step) < RUNAWAY_GRACE {
            assert_eq!(
                rule.observe(Some(LIMIT + 1 + u64::from(step)), at(step)),
                RunawayVerdict::Wait,
                "reading {step} is inside the grace"
            );
            step += 1;
        }
        assert_eq!(
            rule.observe(Some(LIMIT + 1 + u64::from(step)), at(step)),
            RunawayVerdict::Runaway
        );
    }

    #[test]
    fn a_fall_after_the_stop_never_gives_a_runaway() {
        let mut rule = RunawayRule::new(LIMIT + 500, LIMIT);
        for step in 1..=100 {
            assert_eq!(
                rule.observe(Some(LIMIT + 500 - u64::from(step)), at(step)),
                RunawayVerdict::Wait
            );
        }
    }

    #[test]
    fn the_measured_graceful_stop_gives_no_runaway() {
        // The shape of the 2026-11-23 simulation stop (see `RUNAWAY_GRACE`):
        // two rises in 233 ms, then a fall under the limit and a flat tail.
        let mut rule = RunawayRule::new(LIMIT + 10, LIMIT);
        let readings = [
            (55, LIMIT + 40),
            (233, LIMIT + 80),
            (384, LIMIT - 30),
            (596, LIMIT - 40),
            (740, LIMIT - 40),
        ];
        for (ms, used) in readings {
            assert_eq!(
                rule.observe(Some(used), Duration::from_millis(ms)),
                RunawayVerdict::Wait,
                "reading at {ms} ms"
            );
        }
    }

    #[test]
    fn a_flat_reading_restarts_the_grace() {
        let grace = STEP.saturating_mul(3);
        let mut rule = RunawayRule::with_grace(LIMIT + 1, LIMIT, grace);
        assert_eq!(rule.observe(Some(LIMIT + 2), at(1)), RunawayVerdict::Wait);
        assert_eq!(rule.observe(Some(LIMIT + 3), at(2)), RunawayVerdict::Wait);
        // Flat: the job finished the work it had in progress.
        assert_eq!(rule.observe(Some(LIMIT + 3), at(3)), RunawayVerdict::Wait);
        assert_eq!(rule.rises(), 0);
        assert_eq!(rule.observe(Some(LIMIT + 4), at(4)), RunawayVerdict::Wait);
        assert_eq!(rule.observe(Some(LIMIT + 5), at(5)), RunawayVerdict::Wait);
        // The rise started at the flat reading, at(3): 3 steps at at(6).
        assert_eq!(
            rule.observe(Some(LIMIT + 6), at(6)),
            RunawayVerdict::Runaway
        );
    }

    #[test]
    fn a_rise_under_the_limit_or_a_missing_reading_does_not_count() {
        let mut rule = RunawayRule::with_grace(LIMIT + 1, LIMIT, STEP);
        assert_eq!(rule.observe(Some(LIMIT / 2), at(1)), RunawayVerdict::Wait);
        assert_eq!(rule.observe(Some(LIMIT - 1), at(2)), RunawayVerdict::Wait);
        assert_eq!(rule.rises(), 0, "a rise under the limit does not count");
        assert_eq!(rule.observe(None, at(3)), RunawayVerdict::Wait);
        assert_eq!(rule.rises(), 0, "a missing reading ends the rise");
    }

    #[test]
    fn only_a_budget_stop_has_a_rule() {
        assert!(RunawayRule::for_reason(StopReason::User).is_none());
        let rule = RunawayRule::for_reason(StopReason::OverBudget {
            need_bytes: LIMIT + 7,
            limit_bytes: LIMIT,
        });
        assert_eq!(rule.map(|rule| rule.last_bytes()), Some(LIMIT + 7));
    }
}
