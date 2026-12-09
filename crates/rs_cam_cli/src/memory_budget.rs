//! The memory budget of one CLI run (plan B3, B5 and "Architecture" 6,
//! `planning/memory_budget_2026-10-01/PLAN.md`).
//!
//! The precedence, highest first:
//!
//! 1. `--memory-limit <SIZE>` on the command line.
//! 2. `[memory] limit` in the settings file. The CLI reads the file through
//!    `rs_cam_core::settings`, the loader the GUI uses, so the path
//!    resolves the same way: `RS_CAM_SETTINGS`, then `XDG_CONFIG_HOME`,
//!    then `HOME`, then `APPDATA`, then `USERPROFILE`. The text of the
//!    limit reads through `rs_cam_core::budget::settings`.
//! 3. `MemoryLimit::Default`, which reads
//!    `rs_cam_core::budget::DEFAULT_SYSTEM_FRACTION`: half of the system
//!    RAM (operator ruling 2026-10-02). So with no flag and no file the run
//!    has a limit of half of the system RAM. `--memory-limit unlimited`
//!    removes it.
//!
//! When the flag is given, the CLI does not read the file.

use std::sync::OnceLock;

use rs_cam_core::budget::settings as limit_text;
use rs_cam_core::budget::{
    BudgetGuard, MemoryBudget, MemoryLimit, MemoryRoom, ProcessRss, RunawayStop, StopReason,
    format_bytes,
};
use rs_cam_core::settings::{self, LoadedSettings};

/// The budget of this process, set once by `main`.
static BUDGET: OnceLock<MemoryBudget> = OnceLock::new();

/// The memory room of this process (sim perf item C), measured once by
/// `main` right after [`set`] and before any project loads, so the baseline
/// is the idle process.
static ROOM: OnceLock<MemoryRoom> = OnceLock::new();

/// Parse the value of `--memory-limit`: a binary size (`"12GiB"`), a byte
/// count (`"4096"`), `"unlimited"` or `"default"`. The settings file reads
/// its text value through the same core function.
///
/// # Errors
/// A sentence that names the problem, for clap to show.
pub(crate) fn parse_memory_limit(text: &str) -> Result<MemoryLimit, String> {
    limit_text::parse_limit_text(text).map_err(|error| error.to_string())
}

/// The limit of this run: the flag, else the file that `load` reads, and
/// the file's warning when the file was read and not used.
///
/// `load` runs only when there is no flag, so a bad file never warns about
/// a value the flag replaced.
pub(crate) fn limit_from(
    flag: Option<MemoryLimit>,
    load: impl FnOnce() -> LoadedSettings,
) -> (MemoryLimit, Option<String>) {
    let loaded = flag.is_none().then(load);
    let file = loaded
        .as_ref()
        .map_or(MemoryLimit::Default, |loaded| loaded.settings.memory_limit);
    (
        limit_text::resolve_limit(flag, file),
        loaded.and_then(|loaded| loaded.warning),
    )
}

/// Set the budget of this process from the flag and the settings file. A
/// second call has no effect.
///
/// Returns the settings-file warning, for `main` to log after the log
/// subscriber starts.
pub(crate) fn set(flag: Option<MemoryLimit>) -> Option<String> {
    let (limit, warning) = limit_from(flag, settings::load);
    let budget = MemoryBudget::from_setting(limit);
    if BUDGET.set(budget).is_err() {
        tracing::debug!("memory budget already set; the first value stays");
    }
    warning
}

/// Measure the memory room of this process: [`current`], the resident size
/// now and the system memory. `main` calls it once, before any project
/// loads. A second call has no effect.
pub(crate) fn measure_room() {
    let room = MemoryRoom::measure_idle(current(), &ProcessRss);
    if ROOM.set(room).is_err() {
        tracing::debug!("memory room already measured; the first value stays");
    }
}

/// The memory room of this process, for the one preflight
/// (`rs_cam_core::budget::estimate::admit`). When `main` measured none,
/// it measures now.
pub(crate) fn room() -> MemoryRoom {
    *ROOM.get_or_init(|| MemoryRoom::measure_idle(current(), &ProcessRss))
}

/// The budget of this process. When `main` set none, the default: half of
/// the system RAM.
pub(crate) fn current() -> MemoryBudget {
    BUDGET
        .get()
        .copied()
        .unwrap_or_else(|| MemoryBudget::from_setting(MemoryLimit::Default))
}

/// The error of a step that the memory budget stopped, or `None`.
///
/// Read it after a step fails, or after it returns: the step itself sees
/// only the cancel flag and reports a plain cancel.
pub(crate) fn over_budget(guard: &BudgetGuard) -> Option<anyhow::Error> {
    match guard.stop_reason() {
        Some(StopReason::OverBudget {
            need_bytes,
            limit_bytes,
        }) => Some(anyhow::anyhow!(over_budget_message(
            need_bytes,
            limit_bytes
        ))),
        Some(StopReason::User) | None => None,
    }
}

/// The sentence for an over-budget stop: the two values and the three
/// remedies.
pub(crate) fn over_budget_message(need_bytes: u64, limit_bytes: u64) -> String {
    format!(
        "stopped: the job needs about {}, but the memory budget is {}. \
         Pass a larger --memory-limit, raise [memory] limit in settings.toml, \
         or use a coarser --resolution.",
        format_bytes(need_bytes),
        format_bytes(limit_bytes),
    )
}

/// The sentence for a budget stop that the job did not obey: the budget
/// sentence, then what the watch saw.
pub(crate) fn runaway_message(stop: &RunawayStop) -> String {
    format!(
        "{} The job did not stop: the process grew to {} in the {} ms after the stop, \
         so the CLI exits.",
        over_budget_message(stop.used_bytes, stop.limit_bytes),
        format_bytes(stop.used_bytes),
        stop.since_stop.as_millis(),
    )
}

/// The runaway callback of the CLI budget guard: print the budget error to
/// stderr in the form `main` gives an error, then exit with code 1.
///
/// The watch thread calls this. `std::process::exit` ends every thread,
/// also a loop in third-party code that never reads the cancel flag.
#[expect(
    clippy::print_stderr,
    reason = "the CLI error line; the process exits next, so no log subscriber can follow"
)]
pub(crate) fn exit_on_runaway(stop: RunawayStop) {
    eprintln!("Error: {}", runaway_message(&stop));
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rs_cam_core::budget::RunawayStop;

    use super::{over_budget_message, runaway_message};

    #[test]
    fn the_runaway_message_starts_with_the_budget_sentence() {
        let stop = RunawayStop {
            used_bytes: 7 << 30,
            limit_bytes: 6 << 30,
            since_stop: Duration::from_millis(500),
        };
        let message = runaway_message(&stop);
        assert!(message.starts_with(&over_budget_message(7 << 30, 6 << 30)));
        assert!(message.contains("500 ms"), "{message}");
    }
}
