//! GUI project file (format_version=3) diagnostic executor.
//!
//! Loads the project TOML via [`ProjectSession`], executes all enabled
//! toolpaths, runs tri-dexel simulation with cut metrics, checks
//! collisions, and writes structured JSON diagnostics.

use anyhow::{Context, Result};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use tracing::{debug, info, warn};

use rs_cam_core::compute::config::AwaitingPriorStock;
use rs_cam_core::session::generation_plan::{self, Scope};
use rs_cam_core::session::{
    Command, ProjectSession, SessionError, SetMachineKinematicsArgs, SetPostConfigArgs,
    SetSimulationResolutionArgs, SimulationOptions, SimulationResolution, dependencies,
};
use rs_cam_core::stock::simulation_cut::SimulationCutArtifact;

use crate::command::apply_command;

// ── JSON output types ───────────────────────────────────────────────────

/// The CLI's per-toolpath JSON record — a serde VIEW over
/// [`rs_cam_core::session::ToolpathDiagnostic`], not a second copy of it.
///
/// It cannot simply BE the core struct for two reasons that are not going
/// away: it carries the full debug + semantic traces and the collision-check
/// stickout, which the core diagnostic (a GUI/MCP summary) does not; and its
/// key names (`toolpath_name`, `tool`) differ from the core struct's (`name`,
/// `tool_name`) and are read by existing scripts, so `#[serde(flatten)]`
/// would move the wire.
///
/// What it must NOT do is *diverge on the fields both have*. Wave D3 caught
/// the first instance: the A/M9 standing-material and Wave-D1 dropped-band /
/// tip-float channels were published to the GUI and MCP but silently missing
/// here, so a CLI batch run could not see a finding the same session's GUI
/// would show. D3 fixed those five fields by hand; the struct itself stayed
/// a parallel implementation, which is what
/// `ANTIPATTERNS_BACKLOG.md` P3 logged.
///
/// C3 (2026-08-02) closes it structurally. [`Self::from_core`] EXHAUSTIVELY
/// DESTRUCTURES the core diagnostic, so adding a field there is a compile
/// error here until the CLI decides whether to publish it. That is the
/// mechanism — not vigilance, and not a doc comment asking for it. The wire
/// is pinned byte-for-byte by `tests::the_per_toolpath_json_is_byte_stable`,
/// so the derivation could be rebuilt underneath without the JSON moving.
#[derive(Serialize)]
struct ToolpathDiagnostic<'a> {
    toolpath_id: rs_cam_core::ToolpathId,
    toolpath_name: &'a str,
    operation_type: &'a str,
    /// Stable op-kind tag, mirroring
    /// [`rs_cam_core::session::ToolpathDiagnostic::op_kind`]. `Option` only
    /// because it has always serialised as `null` when the session published
    /// no diagnostic; see [`Self::from_core`].
    op_kind: Option<&'a str>,
    tool: &'a str,
    move_count: usize,
    cutting_distance_mm: f64,
    rapid_distance_mm: f64,
    debug_trace: Option<&'a rs_cam_core::trace::debug_trace::ToolpathDebugTrace>,
    semantic_trace: Option<&'a rs_cam_core::trace::semantic_trace::ToolpathSemanticTrace>,
    /// CLI-LOCAL, deliberately. The core diagnostic's `collision_count` is
    /// whatever holder-collision evidence its caller supplied; the CLI reads
    /// the full report of each row of the one
    /// [`rs_cam_core::session::ProjectSession::holder_collision_sweep`] (the
    /// answer of `collision_check` for that toolpath) and reports that.
    /// Better data, not a second opinion on the same data. P22-0c-5: with a
    /// fresh simulation the workpiece part is the stock answer
    /// (`ProjectSession::holder_checks_with_stock`), as the core diagnostic.
    collision_count: usize,
    rapid_collision_count: usize,
    /// CLI-local for the same reason: it comes off the collision report the
    /// core diagnostic never sees.
    min_safe_stickout: Option<f64>,
    /// A/M9, renamed by wave 16 (Checkpoint E ruling A6 — the old name said
    /// *standing*, the number means *untouched*). `null` = **not measured**
    /// (this operation runs no ring cascade), never "nothing left uncut".
    truncated_core_mm2: Option<f64>,
    /// B8: hole-aware sibling of [`Self::truncated_core_mm2`] — the same
    /// truncated core with islands netted out. `null` = not measured.
    untouched_material_mm2: Option<f64>,
    /// B8: area the cascade reached and then dropped every point on — the
    /// oracle's *standing*. An ESTIMATOR of a DIFFERENT quantity from the
    /// core above; never sum or compare the two. `null` = not measured.
    reached_uncut_estimate_mm2: Option<f64>,
    /// Wave D1. `null` = nothing dropped, or nothing that plans bands ran.
    unmachined_band_area_mm2: Option<f64>,
    /// Wave D1. `null` = the operation emits no centrelines (not measured);
    /// `0` = measured and clean.
    tip_float_points: Option<usize>,
    /// Wave D1. `null` under exactly the same condition as
    /// [`Self::tip_float_points`].
    max_tip_float_mm: Option<f64>,
    /// C2 follow-up 2: the shallow band's monotone-cell decomposition
    /// telemetry, carried as ONE object (its five counters only mean
    /// anything together). `null` = **not measured** — the operation is not
    /// a `unified_finish`, or its `monotone_cell_decomposition` dial is off,
    /// or it emitted no Shallow region.
    ///
    /// This is the wire the FALLBACK counts were invisible on: a region
    /// whose reconstructed cells did not select its own emitted lattice
    /// emits the pre-C2 undivided raster and increments
    /// `membership_fallbacks`, and nothing in this report said so.
    monotone_cells: Option<rs_cam_core::finish::unified_finish::MonotoneCellTotals>,
    /// G-RESTRES: the stock a rest operation read — the simulation cell,
    /// the snapshot digest, and the toolpaths carved before it. `null` for
    /// an operation that read no simulated stock. The core record, as MCP
    /// `get_diagnostics` publishes it.
    source_stock: Option<&'a rs_cam_core::compute::source_stock::SourceStockWire>,
    /// P22-0c-3 (operator ruling Q6): the contacts of the contact kernel,
    /// counted by zone kind (`core`, `flute_top`). `null` = no simulation
    /// evidence; `{}` = measured, no contact. The core record.
    contact_zones: Option<&'a std::collections::BTreeMap<&'static str, usize>>,
}

impl<'a> ToolpathDiagnostic<'a> {
    /// Project a core diagnostic onto the CLI wire, adding the three
    /// CLI-only channels.
    ///
    /// The `let ... = core;` destructure below is load-bearing: it has no
    /// `..`, so a new field on
    /// [`rs_cam_core::session::ToolpathDiagnostic`] breaks this build. Bind
    /// it to `_name_unused`-style names if the CLI genuinely should not
    /// publish it — but make that a decision someone wrote down, which is
    /// exactly what D3 found nobody had.
    fn from_core(
        core: &'a rs_cam_core::session::ToolpathDiagnostic,
        debug_trace: Option<&'a rs_cam_core::trace::debug_trace::ToolpathDebugTrace>,
        semantic_trace: Option<&'a rs_cam_core::trace::semantic_trace::ToolpathSemanticTrace>,
        collision_count: usize,
        min_safe_stickout: Option<f64>,
    ) -> Self {
        let rs_cam_core::session::ToolpathDiagnostic {
            toolpath_id,
            name,
            operation_type,
            op_kind,
            tool_name,
            move_count,
            cutting_distance_mm,
            rapid_distance_mm,
            // Superseded by the CLI's own collision check — see the field doc.
            collision_count: _evidence_collision_count,
            rapid_collision_count,
            truncated_core_mm2,
            untouched_material_mm2,
            reached_uncut_estimate_mm2,
            unmachined_band_area_mm2,
            tip_float_points,
            max_tip_float_mm,
            monotone_cells,
            source_stock,
            contact_zones,
        } = core;

        Self {
            toolpath_id: *toolpath_id,
            toolpath_name: name,
            operation_type,
            op_kind: Some(op_kind),
            tool: tool_name,
            move_count: *move_count,
            cutting_distance_mm: *cutting_distance_mm,
            rapid_distance_mm: *rapid_distance_mm,
            debug_trace,
            semantic_trace,
            collision_count,
            rapid_collision_count: *rapid_collision_count,
            min_safe_stickout,
            truncated_core_mm2: *truncated_core_mm2,
            untouched_material_mm2: *untouched_material_mm2,
            reached_uncut_estimate_mm2: *reached_uncut_estimate_mm2,
            unmachined_band_area_mm2: *unmachined_band_area_mm2,
            tip_float_points: *tip_float_points,
            max_tip_float_mm: *max_tip_float_mm,
            monotone_cells: *monotone_cells,
            source_stock: source_stock.as_ref(),
            contact_zones: contact_zones.as_ref(),
        }
    }
}

/// P22-0c-5 (P22-0c-4 open Q3): the holder count of one toolpath in
/// `summary.json` and its `tp_*.json`. `check` is the session-door outcome
/// (`ProjectSession::holder_checks_with_stock`), `report` the CLI's own
/// collision report of the toolpath, `failed` its failed mesh check. A
/// stock answer (`MeasuredOnStock(n)`) takes the place of the mesh
/// workpiece hits; the obstacle and stock-box hits of the report stay.
/// `None` = the check failed (a count that does not exist).
fn summary_holder_count(
    check: Option<rs_cam_core::stock::collision::HolderCollisionCheck>,
    report: Option<&rs_cam_core::stock::collision::CollisionReport>,
    failed: bool,
) -> Option<usize> {
    use rs_cam_core::stock::collision::{CollisionKind, HolderCollisionCheck};
    match check {
        Some(HolderCollisionCheck::MeasuredOnStock(n)) => Some(
            n + report.map_or(0, |r| {
                r.collisions
                    .iter()
                    .filter(|c| c.kind != CollisionKind::Workpiece)
                    .count()
            }),
        ),
        Some(HolderCollisionCheck::Failed) => None,
        Some(HolderCollisionCheck::Measured(_) | HolderCollisionCheck::NotApplicable) | None => {
            (!failed).then(|| report.map_or(0, |r| r.collisions.len()))
        }
    }
}

#[derive(Serialize)]
struct ToolpathSummaryEntry {
    id: rs_cam_core::ToolpathId,
    name: String,
    operation: String,
    status: String,
    move_count: usize,
    /// `null` = **the collision check did not run or failed**, never "no
    /// collisions". `Some(0)` is a check that ran and found none.
    ///
    /// Mirrors `truncated_core_mm2` above and the core rule that `None` means
    /// not measured while `Some(0)` means measured clean. Until 2026-09-17
    /// this was a bare `usize` and a failed check shipped `0`.
    collision_count: Option<usize>,
    /// K8 (feeds contract P5b): the lineage of the generated toolpath, the
    /// JSON of MCP `get_toolpath_lineage`. With no result it is the stored
    /// lineage (P13b); `null` when the toolpath has no tool.
    lineage: Option<serde_json::Value>,
    /// P29-10 (10d): the verdict rows of the toolpath from the one door
    /// (`ProjectSession::limit_rows`), the rows of MCP
    /// `get_tool_load_report` `limit_rows`: one row per gate and cut group.
    limit_rows: Vec<rs_cam_core::limits::CheckRow>,
    /// P30-1: the record of the feeds that an export of the toolpath emits
    /// now (`ProjectSession::emitted_feeds`, the record of the G-code header
    /// and of MCP `get_tool_load_report` `emitted_feeds`); `null` with no
    /// result.
    emitted_feeds: Option<rs_cam_core::session::EmittedFeeds>,
    /// Operator ruling 2026-11-15: the text of the export warning
    /// `export.feed_above_stated` of this toolpath
    /// (`EmittedFeeds::above_stated_warning`); `null` when no move runs
    /// above a stated feed.
    emitted_feeds_warning: Option<String>,
    /// The cycle time of the toolpath in seconds, from the closing
    /// simulation (`session::cycle_time::toolpath_cycle_time`: the
    /// kinematic integral of the stored motion, else the simulated
    /// segment time). `null` = no simulated evidence for the toolpath;
    /// never a time from distance over feed.
    runtime_s: Option<f64>,
    /// What `runtime_s` measures (`CycleTimeBasis::qualifier`); `null`
    /// with no `runtime_s`.
    runtime_basis: Option<&'static str>,
}

/// One operation that never generated because an upstream simulated stock was
/// missing (W5 item f).
///
/// The same six keys the MCP surfaces report: the waiting operation's id,
/// index and name, with [`AwaitingPriorStock`] flattened under them. The CLI
/// held no typed blocked answer at all before this, so a blocked operation
/// appeared NOWHERE in `summary.json` — the core builds a diagnostic only for
/// an operation that has a result, and both per-toolpath loops skip the same
/// set. An absent row cannot say "waiting".
#[derive(Debug, Clone, Serialize)]
pub(crate) struct BlockedEntry {
    pub toolpath_id: rs_cam_core::ToolpathId,
    pub toolpath_index: usize,
    pub name: String,
    #[serde(flatten)]
    pub block: AwaitingPriorStock,
}

/// One enabled operation whose generation failed in a walk, and that does
/// not wait on upstream stock (G-FAILEDOP).
///
/// The core builds no diagnostic for an operation with no result, so
/// `per_toolpath` holds no row for it. This row keeps the failure on
/// record: a missing row is absent evidence, not a clean verdict.
/// `summary.json` writes it under `generation_errors`; `variants.json`
/// writes it under `generation_errors` of each variant.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct GenerationErrorEntry {
    pub toolpath_id: rs_cam_core::ToolpathId,
    pub toolpath_index: usize,
    pub name: String,
    /// The `Display` text of the core `SessionError`. MCP `generate_all`
    /// gives the same text in `errors[].message`.
    pub error: String,
}

/// Was this generation failure a WAIT on upstream simulated stock, or a fault?
///
/// The CLI holds no `ComputeStatus`, so it asks the dependency edges: a Stock
/// edge out of this operation whose state is `Pending` is the blocked case.
/// `None` means a genuine failure, which the caller logs and carries.
///
/// The blocker is the nearest enabled source `primary_edges` picks, which is
/// the operation the GUI's own message names.
fn blocked_entry(
    session: &ProjectSession,
    toolpath: rs_cam_core::ToolpathId,
    index: usize,
    error: &rs_cam_core::session::SessionError,
) -> Option<BlockedEntry> {
    let edges = dependencies::primary_edges(session);
    let stock = edges.iter().find(|e| {
        e.from == toolpath
            && e.kind == dependencies::EdgeKind::Stock
            && dependencies::state(e, session) == dependencies::EdgeState::Pending
    })?;
    let blocker = stock
        .on
        .and_then(|id| session.find_toolpath_config_by_id(id));
    let name = session
        .find_toolpath_config_by_id(toolpath)
        .map_or_else(|| format!("toolpath {index}"), |(_, tc)| tc.name.clone());
    let message = match blocker.as_ref() {
        Some((_, tc)) => format!(
            "waiting on the simulated stock '{}' leaves. Generate it, simulate, then generate this operation. The generator refused with: {error}",
            tc.name
        ),
        None => format!(
            "waiting on simulated stock, and no enabled operation above it can leave any. The generator refused with: {error}"
        ),
    };
    Some(BlockedEntry {
        toolpath_id: toolpath,
        toolpath_index: index,
        name,
        block: AwaitingPriorStock {
            blocking_toolpath_id: stock.on,
            blocking_toolpath_index: blocker.map(|(i, _)| i),
            message,
        },
    })
}

/// Where the cell size of a run came from (G-RESTRES).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ResolutionSource {
    /// The project file's stored value: `[job.simulation] resolution_mm`,
    /// or auto when the key is absent.
    Project,
    /// `--resolution` replaced the stored value for this run.
    Override,
}

/// The cell size a run simulated at, as `summary.json` states it.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct ResolutionUsed {
    /// The cell every simulation of the run used, in mm.
    pub mm: f64,
    /// `"auto"` or `"fixed"`: the mode the run used.
    pub mode: &'static str,
    /// Whether the value is the project's own or `--resolution`.
    pub source: ResolutionSource,
    /// The project file's value, in mm, before any override.
    pub project_mm: f64,
}

/// Settle the cell size of a run on the session (G-RESTRES).
///
/// Operator ruling 2026-09-24: the project file stores the ONE simulation
/// resolution, and the GUI, MCP and the CLI all read it, so a rest cascade
/// needs no `--resolution`. An explicit `--resolution` still overrides: it
/// SETS the in-memory session value through `SetSimulationResolution`, the
/// door the GUI panel and MCP take, and the output says `override`.
///
/// # Errors
/// - when `--resolution` is not a positive cell size;
/// - when the plan simulates and the cell is coarser than the rest needs,
///   with the sentence MCP and the GUI give
///   (`ProjectSession::rest_resolution_refusal`).
pub(crate) fn settle_cell_size(
    session: &mut ProjectSession,
    supplied: Option<f64>,
    plans_a_simulation: bool,
) -> Result<ResolutionUsed> {
    let project_mm = session.simulation_resolution_mm();
    let source = match supplied {
        None => ResolutionSource::Project,
        Some(cell) => {
            anyhow::ensure!(
                cell.is_finite() && cell > 0.0,
                "--resolution {cell} is not a positive cell size in mm"
            );
            let _ = session
                .apply(Command::SetSimulationResolution(
                    SetSimulationResolutionArgs {
                        resolution: SimulationResolution::Fixed(cell),
                    },
                ))
                .map_err(|e| anyhow::anyhow!("--resolution {cell}: {e}"))?;
            ResolutionSource::Override
        }
    };
    if plans_a_simulation && let Some(refusal) = session.rest_resolution_refusal() {
        anyhow::bail!("{refusal}");
    }
    Ok(ResolutionUsed {
        mm: session.simulation_resolution_mm(),
        mode: match session.simulation_resolution() {
            SimulationResolution::Auto => "auto",
            SimulationResolution::Fixed(_) => "fixed",
        },
        source,
        project_mm,
    })
}

/// The feed modulation switch a run used, and where it came from (operator
/// rulings 2026-11-15).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct FeedModulationUsed {
    /// The switch of the session during the run (`off`, `cap_only`,
    /// `full`).
    pub state: rs_cam_core::session::FeedModulationSwitch,
    /// `project`: the stored value of the project file
    /// (`[job.simulation] feed_modulation`, cap only with no key).
    /// `override`: `--feed-modulation` set another value for this run.
    pub source: &'static str,
}

/// Settle the feed modulation switch of a run on the session (operator
/// ruling 2026-11-15). The project file stores the ONE switch, and the GUI,
/// MCP and the CLI all read it. `--feed-modulation <off|cap-only|full>`
/// (`flag`) SETS the in-memory session value through `SetFeedModulation`,
/// the door the GUI control and MCP take. A flag that states the stored
/// value changes nothing, and the source stays `project`.
///
/// # Errors
/// The refusal of the session. The command has none today.
pub(crate) fn settle_feed_modulation(
    session: &mut ProjectSession,
    flag: Option<rs_cam_core::session::FeedModulationSwitch>,
) -> Result<FeedModulationUsed> {
    use rs_cam_core::session::SetFeedModulationArgs;
    let source = match flag {
        Some(switch) if switch != session.feed_modulation() => {
            let _ = session
                .apply(Command::SetFeedModulation(SetFeedModulationArgs { switch }))
                .map_err(|e| anyhow::anyhow!("--feed-modulation: {e}"))?;
            "override"
        }
        Some(_) | None => "project",
    };
    Ok(FeedModulationUsed {
        state: session.feed_modulation(),
        source,
    })
}

/// The options of one walk over the generation plan.
pub(crate) struct PlanWalkOptions {
    /// The part of the project the walk makes current.
    pub scope: Scope,
    /// `--resolution`, when the caller passed it. `None` reads the stored
    /// project value (G-RESTRES).
    pub resolution: Option<f64>,
    /// Toolpaths the walk does not generate and the simulation skips.
    pub skip_ids: Vec<rs_cam_core::ToolpathId>,
    /// `Some`: `--feed-modulation`; the walk sets the feed modulation
    /// switch of the session to it. `None`: the walk reads the stored
    /// switch of the project ([`settle_feed_modulation`]).
    pub feed_modulation: Option<rs_cam_core::session::FeedModulationSwitch>,
    pub modulation_strategy: rs_cam_core::dressup::feed_modulation::ModulationStrategy,
    pub modulation_feed_scale: f64,
    /// Run one simulation over the whole project after the last step. The
    /// plan emits no trailing full step, so every reading of metrics,
    /// collisions and diagnostics needs this simulation.
    pub closing_simulation: bool,
    /// `true`: the walk does not generate an operation that holds a
    /// result, and it runs no Simulate step for an operation it does not
    /// generate (one that holds a result, or one in `skip_ids`). The rule
    /// for "holds a current result" is the GUI plan driver's
    /// (`submit_plan_step`): `ProjectSession::result_at(index).is_some()`,
    /// because every edit that moves an input drops the result. `false`
    /// (`project`, `rough-score`): the walk runs every step.
    pub skip_current: bool,
    /// `Some`: an earlier walk settled the cell size and the feed
    /// modulation switch on the session this one is a clone of. The walk
    /// applies no settle command and reports these records. `None`: the
    /// walk settles both ([`settle_cell_size`], [`settle_feed_modulation`]).
    pub settled: Option<(ResolutionUsed, FeedModulationUsed)>,
}

/// What one walk over the generation plan did.
pub(crate) struct PlanWalk {
    /// The cell size the walk simulated at, and where it came from.
    pub resolution: ResolutionUsed,
    /// The feed modulation switch the walk ran with, and where it came
    /// from.
    pub feed_modulation: FeedModulationUsed,
    /// The number of simulations the walk ran, the closing one included.
    /// P2: a plan step is a carve, not a simulation ([`Self::carves`]).
    pub simulations: usize,
    /// P2: the number of plan steps the walk carved
    /// (`ProjectSession::carve_plan_stock`).
    pub carves: usize,
    /// Operations that never generated because an upstream simulated stock
    /// was missing. An EMPTY list means none were blocked.
    pub blocked: Vec<BlockedEntry>,
    /// Operations whose generation failed for a reason that is not a
    /// wait on upstream stock (G-FAILEDOP). An EMPTY list means none
    /// failed.
    pub failed: Vec<GenerationErrorEntry>,
    /// The number of operations the walk generated (refused runs included).
    pub generated: usize,
    /// The number of Generate steps the walk did not run because the
    /// operation held a result (`PlanWalkOptions::skip_current`).
    pub already_current: usize,
    /// The wall seconds of the Generate steps.
    pub generate_s: f64,
    /// The wall seconds of the simulations, the closing one included.
    pub simulate_s: f64,
    /// P2: the wall seconds of the plan carves.
    pub carve_s: f64,
    /// The S5 prefix memo counters of the walk.
    pub sim_memo: rs_cam_core::compute::sim_prefix::SimPrefixStats,
}

/// Walk `session::generation_plan::plan` for `opts.scope`, and optionally run
/// the closing simulation. The walk has its own budget guard and watch
/// thread; a command that runs more than one walk makes one guard and
/// calls [`run_generation_plan_under`].
///
/// # Errors
/// - when [`resolve_cell_size`] refuses the cell size;
/// - when a simulation step fails.
pub(crate) fn run_generation_plan(
    session: &mut ProjectSession,
    opts: &PlanWalkOptions,
) -> Result<PlanWalk> {
    // B3: one budget guard for the whole walk. Its watch thread sets the
    // flag when the process goes over `--memory-limit`, so every step stops
    // at its next flag read. With no limit, no thread starts and the flag
    // stays a plain cancel flag that nothing sets.
    let guard = std::sync::Arc::new(rs_cam_core::budget::BudgetGuard::new(
        crate::memory_budget::current(),
    ));
    // The runaway exit: a loop that never reads the flag (the 2026-11-23
    // `i_overlay` contour walk) does not stop at a budget stop. The watch
    // thread then ends the process with the budget message.
    let _watch = guard.watch_with_runaway(crate::memory_budget::exit_on_runaway);
    run_generation_plan_under(session, opts, &guard)
}

/// [`run_generation_plan`] under the budget guard of the caller. The guard
/// measures the whole process, so `variants` holds one guard and one watch
/// thread for every walk it runs, also for walks on more than one thread.
///
/// # Errors
/// As [`run_generation_plan`].
pub(crate) fn run_generation_plan_under(
    session: &mut ProjectSession,
    opts: &PlanWalkOptions,
    guard: &rs_cam_core::budget::BudgetGuard,
) -> Result<PlanWalk> {
    let combined_skip = &opts.skip_ids;
    let resolution = opts.resolution;
    // Operator ruling 2026-11-15: the ONE stored switch decides; the flag
    // sets it off on the in-memory session.
    let feed_modulation = match opts.settled.as_ref() {
        Some((_, settled)) => *settled,
        None => settle_feed_modulation(session, opts.feed_modulation)?,
    };
    let adaptive_feed_modulation = feed_modulation.state.mode().is_some();
    let modulation_strategy = opts.modulation_strategy;
    let modulation_feed_scale = opts.modulation_feed_scale;
    // 2c. W5 item (f): the cell size is REFUSED, never guessed, whenever the
    // plan has to simulate. `--resolution` no longer carries a clap default,
    // because clap cannot see the project and the question only has an answer
    // once the edges are known.
    let steps = generation_plan::plan(session, opts.scope);
    let plans_a_simulation = steps
        .iter()
        .any(|step| matches!(step, generation_plan::Step::Simulate { .. }));
    let resolution = match opts.settled.as_ref() {
        Some((settled, _)) => {
            if plans_a_simulation && let Some(refusal) = session.rest_resolution_refusal() {
                anyhow::bail!("{refusal}");
            }
            settled.clone()
        }
        None => settle_cell_size(session, resolution, plans_a_simulation)?,
    };

    // 3. Walk the plan core owns. Setup order, then `toolpath_indices`, with
    // a Simulate step immediately before every operation that starts from
    // remaining stock and has no snapshot. There is no cap and no ladder: the
    // list is finite and no step is retried, so the GUI, the MCP server and
    // this command cannot disagree about what "make the project current"
    // means.
    //
    // B3: the budget guard of the caller covers the whole walk.
    let cancel: &AtomicBool = guard.flag();
    let sim_opts = SimulationOptions {
        resolution: rs_cam_core::session::SimulationResolution::Fixed(resolution.mm),
        skip_ids: combined_skip.clone(),
        // P20c: the gates grade the feed the machine reaches, as the GUI
        // and `SimulationOptions::default()` do (surface parity).
        use_predicted_feed_in_gates: true,
        adaptive_feed_modulation,
        modulation_strategy,
        modulation_feed_scale,
    };
    // Sim perf item C: the plan-start preflight of the GUI, on core's plan
    // need and the room of this process, before the walk generates. A
    // refusal writes nothing: no step ran, so no G-code exists.
    let room = crate::memory_budget::room();
    if (plans_a_simulation || opts.closing_simulation)
        && let Some(last_setup) = session.list_setups().len().checked_sub(1)
    {
        // The CLI is a batch surface (mesh on request): no CLI run builds a
        // display mesh, so its need books no display terms.
        let need = session.plan_simulation_need(
            last_setup,
            rs_cam_core::compute::simulate::SimReadsKind::Batch,
        );
        if let Err(refusal) = rs_cam_core::budget::estimate::admit(&room, &need) {
            anyhow::bail!(
                "{}",
                refusal.describe(rs_cam_core::budget::estimate::PreflightJob::GenerateAll)
            );
        }
    }
    // CMP-23: the S5 prefix memo. The plan's simulations are prefixes of one
    // another — exactly the shape the memo exists for. The cache is local to
    // this run: it holds one snapshot, it is single-slot and in-process, and
    // it dies with the command.
    let mut sim_cache = rs_cam_core::compute::sim_prefix::SimPrefixCache::new();
    // P2: the running stock of the plan carves. Local to this walk, as the
    // S5 cache is.
    let mut plan_cache = rs_cam_core::compute::plan_carve::PlanStockCache::new();
    let mut simulations = 0usize;
    let mut carves = 0usize;
    let mut carve_s = 0.0_f64;
    let mut blocked: Vec<BlockedEntry> = Vec::new();
    let mut failed: Vec<GenerationErrorEntry> = Vec::new();
    let mut generated = 0usize;
    let mut already_current = 0usize;
    let mut generate_s = 0.0_f64;
    let mut simulate_s = 0.0_f64;
    // `skip_current`: the walk does not generate this operation.
    let not_generated = |session: &ProjectSession, id: rs_cam_core::ToolpathId| {
        opts.skip_current
            && (combined_skip.contains(&id)
                || session
                    .find_toolpath_config_by_id(id)
                    .is_some_and(|(index, _)| session.result_at(index).is_some()))
    };
    for step in &steps {
        match *step {
            generation_plan::Step::Simulate { upto, .. } => {
                // `skip_current`: a Simulate step gives `upto` its
                // prior-stock snapshot for its generation. The walk does
                // not generate `upto`, so the step has no reader. The
                // closing simulation gives every snapshot again.
                if not_generated(session, upto) {
                    continue;
                }
                // A setup whose earlier operation is already blocked cannot
                // be unlocked by another simulation: the phantom scan latches
                // on the first enabled operation with no result, which is
                // that one. Skip the step instead of paying for it.
                if blocked.iter().any(|b| b.toolpath_id == upto) {
                    continue;
                }
                // P2: the step carves the prior stock of `upto` only. It
                // stores no simulation; the closing simulation below is the
                // one simulation of the walk.
                carves += 1;
                let started = std::time::Instant::now();
                let carve = session
                    .carve_plan_stock(upto, &sim_opts, cancel, &mut plan_cache, &room)
                    .map_err(|error| {
                        crate::memory_budget::over_budget(guard)
                            .unwrap_or_else(|| anyhow::Error::from(error))
                    })?;
                let seconds = started.elapsed().as_secs_f64();
                carve_s += seconds;
                debug!(
                    upto = upto.raw(),
                    seconds,
                    entries_carved = carve.as_ref().map_or(0, |c| c.entries_carved),
                    entries_reused = carve.as_ref().map_or(0, |c| c.entries_reused),
                    slot = carve.is_some(),
                    "plan carve finished"
                );
            }
            generation_plan::Step::Generate { toolpath, index } => {
                if combined_skip.contains(&toolpath) {
                    continue;
                }
                if opts.skip_current && session.result_at(index).is_some() {
                    already_current += 1;
                    debug!(
                        toolpath = toolpath.raw(),
                        "not generated: it already holds a current result"
                    );
                    continue;
                }
                generated += 1;
                let started = std::time::Instant::now();
                let outcome = session.generate_toolpath(index, cancel);
                generate_s += started.elapsed().as_secs_f64();
                if let Err(error) = outcome {
                    // A budget stop ends the walk. Warn-and-continue would
                    // run the next steps, and the closing simulation, over
                    // the stop.
                    if let Some(stop) = crate::memory_budget::over_budget(guard) {
                        return Err(stop);
                    }
                    match blocked_entry(session, toolpath, index, &error) {
                        Some(entry) => {
                            warn!(
                                toolpath = %entry.name,
                                "operation is waiting on upstream simulated stock"
                            );
                            blocked.push(entry);
                        }
                        None => {
                            warn!(index, error = %error, "toolpath generation failed");
                            failed.push(GenerationErrorEntry {
                                toolpath_id: toolpath,
                                toolpath_index: index,
                                name: session.find_toolpath_config_by_id(toolpath).map_or_else(
                                    || format!("toolpath {index}"),
                                    |(_, tc)| tc.name.clone(),
                                ),
                                error: error.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    // RETENTION edit 1: the walk has no more plan carves. Keep the counters
    // and drop the held plan stock, so that the closing simulation does not
    // run beside it.
    let plan_carve_stats = plan_cache.stats();
    if tracing::enabled!(tracing::Level::DEBUG) {
        use rs_cam_core::budget::UsageProbe;
        let rss_before_bytes = rs_cam_core::budget::ProcessRss.used_bytes();
        let held = plan_cache.is_held();
        plan_cache.clear();
        let rss_after_bytes = rs_cam_core::budget::ProcessRss.used_bytes();
        debug!(
            held,
            rss_before_bytes, rss_after_bytes, "plan carve cache cleared"
        );
    } else {
        plan_cache.clear();
    }

    // 4. The closing simulation. The plan emits no trailing full step, and
    // every reading below (metrics, collisions, the diagnostics) is taken
    // from one simulation over the whole project.
    if opts.closing_simulation {
        simulations += 1;
        let started = std::time::Instant::now();
        session
            .run_simulation_memoized(
                &sim_opts,
                cancel,
                Some(rs_cam_core::compute::sim_prefix::SimMemo {
                    cache: &mut sim_cache,
                    store: true,
                }),
                &room,
            )
            .map_err(|error| {
                crate::memory_budget::over_budget(guard)
                    .unwrap_or_else(|| anyhow::Error::from(error))
            })?;
        let seconds = started.elapsed().as_secs_f64();
        simulate_s += seconds;
        debug!(seconds, "closing simulation finished");
    }
    info!(
        steps = steps.len(),
        simulations,
        carves,
        blocked = blocked.len(),
        failed = failed.len(),
        "generation plan finished"
    );
    debug!(
        generated,
        already_current, generate_s, simulate_s, carve_s, "generation plan counts"
    );
    tracing::info!(
        lookups = plan_carve_stats.lookups,
        hits = plan_carve_stats.hits,
        entries_reused = plan_carve_stats.entries_reused,
        misses = plan_carve_stats.misses,
        "P2 plan carve cache over the generation plan"
    );

    let sim_memo_stats = sim_cache.stats();
    tracing::info!(
        lookups = sim_memo_stats.lookups,
        hits = sim_memo_stats.hits,
        entries_reused = sim_memo_stats.entries_reused,
        snapshots_stored = sim_memo_stats.snapshots_stored,
        size_refusals = sim_memo_stats.size_refusals,
        phantom_refusals = sim_memo_stats.phantom_refusals,
        "S5 prefix memo over the generation plan"
    );
    Ok(PlanWalk {
        resolution,
        feed_modulation,
        simulations,
        carves,
        blocked,
        failed,
        generated,
        already_current,
        generate_s,
        simulate_s,
        carve_s,
        sim_memo: sim_memo_stats,
    })
}

#[derive(Serialize)]
struct ProjectSummary {
    project: String,
    setup_count: usize,
    toolpath_count: usize,
    total_cutting_distance_mm: f64,
    total_rapid_distance_mm: f64,
    /// U2 (2026-10-01): this figure and the three below come from the cut
    /// trace. Without a trace each one is `null` (NOT MEASURED), never 0.0,
    /// and `cut_metrics_not_measured` names the reason.
    total_runtime_s: Option<f64>,
    /// LH-1: air cut over TOTAL runtime (cutting + rapids) - the measure
    /// every threshold in the codebase uses. The cutting-time reading of the
    /// same seconds ships beside it so neither travels unnamed.
    air_cut_pct_of_total_runtime: Option<f64>,
    air_cut_pct_of_cutting_time: Option<f64>,
    average_engagement: Option<f64>,
    /// Why the four cut-trace figures above are `null`. `null` when they
    /// are measured. The text is core's `ProjectDiagnostics` reason.
    cut_metrics_not_measured: Option<rs_cam_core::session::CutMetricsNotMeasured>,
    /// Holder/shank collisions summed over the toolpaths whose check RAN.
    /// Read it with `collision_checks_failed` — a zero here means nothing on
    /// its own if some checks did not complete.
    collision_count: usize,
    /// How many per-toolpath collision checks failed to run. `0` means
    /// `collision_count` is a sum over every toolpath.
    collision_checks_failed: usize,
    rapid_collision_count: usize,
    /// CMP-25: the validator's findings for this project.
    ///
    /// The validator reached the GUI, MCP and the core export precondition
    /// and not this command, so the batch CLI's only machine-readable
    /// artifact carried no row of this class at all.
    ///
    /// W5 item (g) renamed the key from `stale_defaults`. `stale` names one
    /// state on this wire: a row whose inputs changed after it generated. A
    /// finding here says the parameter was NEVER CHOSEN, and still sits at a
    /// default that does not suit the tool or the material. Two meanings
    /// under one stem made the word useless.
    ///
    /// An EMPTY list means none of the validator's four rules fired. It does
    /// NOT mean the project carries no such parameter — the rule library is
    /// closed at four, and `compute::validate`'s header says why.
    default_findings: Vec<rs_cam_core::compute::validate::StaleDefault>,
    /// W5 item (f): operations that never generated because an upstream
    /// simulated stock was missing. An EMPTY list means none were blocked.
    awaiting_prior_stock: Vec<BlockedEntry>,
    /// G-FAILEDOP: the enabled operations whose generation failed, each
    /// with the core error text. They have no `per_toolpath` row. An EMPTY
    /// list means no generation failed.
    generation_errors: Vec<GenerationErrorEntry>,
    /// G-RESTRES: the ONE cell every simulation of the run used, its mode,
    /// and whether it is the project file's value or `--resolution`.
    simulation_resolution: ResolutionUsed,
    per_toolpath: Vec<ToolpathSummaryEntry>,
    /// F113: core's project verdict, `{kind, <fields>, headline}`. The
    /// same object the MCP `get_diagnostics` reply carries.
    verdict: rs_cam_core::session::ProjectVerdict,
    /// Checkpoint K (g2) — the operating point `verdict` and every
    /// per-toolpath gate reading were taken at. Default flipped to
    /// `true` when a simulation of the run modulated the feeds (the
    /// switch was cap only or full); `feed_modulation.state` names which.
    adaptive_feed_modulation: bool,
    /// Human-readable form of the same fact, including the strategy and
    /// feed scale that shaped the rewritten feeds.
    modulation_state: String,
    /// Operator ruling 2026-11-15: the ONE stored feed modulation switch
    /// the run used (`state`: `on`, `off`) and whether it is the project
    /// file's value or `--no-adaptive-feed-modulation` (`source`:
    /// `project`, `override`).
    feed_modulation: FeedModulationUsed,
    /// S4: one entry per stock change of every setup, with the volume the
    /// closing simulation measured. Absent when the project has none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stock_changes: Vec<StockChangeSummaryEntry>,
    /// F051/F067: what the G-code export checks found. Absent without
    /// `--emit-gcode`.
    #[serde(skip_serializing_if = "Option::is_none")]
    gcode_export: Option<GcodeExportSummary>,
    /// Sim perf item C: the display stride that the memory preflight gave
    /// the closing simulation, `{stride, message}`, the shape of the MCP
    /// reply key of item D. Absent at stride 1. The CLI shows no mesh, so
    /// no other number of this file reads the stride.
    #[serde(skip_serializing_if = "Option::is_none")]
    display_degrade: Option<DisplayDegradeSummary>,
}

/// The display degrade of the closing simulation in `summary.json`.
#[derive(Serialize)]
struct DisplayDegradeSummary {
    stride: u32,
    message: String,
}

/// The program text and its `summary.json` record, or the refusal.
/// The checked export of `project --emit-gcode`: the export (the program
/// and the facts the run book reads) and its `summary.json` record.
type CheckedExport =
    Result<(rs_cam_core::gcode::ExportedGcode, GcodeExportSummary), rs_cam_core::gcode::EmitError>;

/// The G-code export of one `project` run in `summary.json` (F051, F067).
#[derive(Clone, Serialize)]
pub(crate) struct GcodeExportSummary {
    /// The emit error when the emitter could not write valid G-code (an
    /// `emit.*` id: inch units, a bad feed, controller compensation);
    /// `null` when it wrote. No finding refuses (K6, ruling Q6).
    refused: Option<String>,
    /// How many machine-safety findings the pass raised, and how many are
    /// at error severity. The pass runs before the rapid rewrite.
    machine_safety_findings: usize,
    machine_safety_errors: usize,
    /// One line per criterion that exceeded a bound that may not refuse.
    load_advisories: Vec<String>,
    /// K6: one line per finding the export warns on, as the program
    /// header prints it (`WARNING <danger> <id> <toolpath>: <face>`).
    warnings: Vec<String>,
    /// W2.5: feeds modulated from a simulation the session no longer holds.
    feeds_cautions: Vec<String>,
    /// P30-1: the record of the feeds of each emitted toolpath.
    emitted_feeds: Vec<rs_cam_core::session::NamedEmittedFeeds>,
}

impl GcodeExportSummary {
    fn refused(refusal: &rs_cam_core::gcode::EmitError) -> Self {
        Self {
            refused: Some(refusal.to_string()),
            machine_safety_findings: 0,
            machine_safety_errors: 0,
            load_advisories: Vec::new(),
            warnings: Vec::new(),
            feeds_cautions: Vec::new(),
            emitted_feeds: Vec::new(),
        }
    }
}

/// How many machine-safety findings stderr names one by one; the rest are
/// a count. The same cap as the GUI and MCP reply
/// (`rs_cam_viz::io::export::machine_safety_report`). One program once
/// raised 18 680 findings.
const MACHINE_SAFETY_STDERR_LINES: usize = 5;

/// F051/F067: print what the export checks found to stderr, and return
/// the program text and the `summary.json` record. `run` and `project`
/// both take it. The destructure names every field, so a check the core
/// door adds does not compile until this surface shows it.
pub(crate) fn report_export_checks(
    exported: rs_cam_core::gcode::ExportedGcode,
) -> (String, GcodeExportSummary) {
    use rs_cam_core::export::gcode_validator::Severity;
    let rs_cam_core::gcode::ExportedGcode {
        gcode,
        machine_safety,
        load_outcome,
        warnings,
        feeds_cautions,
        emitted_feeds,
    } = exported;
    let errors = machine_safety
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    if !machine_safety.is_empty() {
        eprintln!(
            "machine-safety: {} findings, {errors} at error severity{}",
            machine_safety.len(),
            if errors > 0 {
                ". Do not run this program until you fix them."
            } else {
                "."
            }
        );
    }
    for finding in machine_safety.iter().take(MACHINE_SAFETY_STDERR_LINES) {
        eprintln!(
            "  [{:?}] line {}: {}",
            finding.severity, finding.line, finding.message
        );
    }
    if machine_safety.len() > MACHINE_SAFETY_STDERR_LINES {
        eprintln!(
            "  ... and {} more.",
            machine_safety.len() - MACHINE_SAFETY_STDERR_LINES
        );
    }
    if let Some(report) = load_outcome.report() {
        eprintln!("{report}");
    }
    if let Some(report) = rs_cam_core::gcode::warnings_report(&warnings) {
        eprintln!("{report}");
    }
    for caution in &feeds_cautions {
        eprintln!("feeds caution: {caution}");
    }
    if let Some(report) = rs_cam_core::session::emitted_feeds_report(&emitted_feeds) {
        eprintln!("{report}");
    }
    let rs_cam_core::gcode::LoadPolicyOutcome { advisories } = load_outcome;
    let summary = GcodeExportSummary {
        refused: None,
        machine_safety_findings: machine_safety.len(),
        machine_safety_errors: errors,
        load_advisories: advisories,
        warnings: warnings
            .iter()
            .map(rs_cam_core::gcode::ExportWarning::header_line)
            .collect(),
        feeds_cautions,
        emitted_feeds,
    };
    (gcode, summary)
}

/// One stock change in `summary.json` (S4). `volume_label` is the text the
/// GUI row, the MCP reply and the stderr line print.
#[derive(Serialize)]
struct StockChangeSummaryEntry {
    setup_index: usize,
    setup_id: rs_cam_core::ids::SetupId,
    id: usize,
    name: String,
    enabled: bool,
    op: &'static str,
    kind: &'static str,
    /// S6: `stock_material` or `own_material` for an add; `null` for a
    /// remove, which ignores it.
    cut_as: Option<&'static str>,
    /// `null` when the change has no measured volume (disabled, or not in
    /// the simulation).
    added_mm3: Option<f64>,
    removed_mm3: Option<f64>,
    volume_label: String,
    /// The one-line summary that stderr prints.
    line: String,
}

impl StockChangeSummaryEntry {
    fn of(row: &rs_cam_core::session::StockChangeRow) -> Self {
        let volume = row.volume.as_ref().ok();
        Self {
            setup_index: row.setup_index,
            setup_id: row.setup_id,
            id: row.change.id.raw(),
            name: row.change.name.clone(),
            enabled: row.change.enabled,
            op: row.change.op.label(),
            kind: row.change.geometry.kind_label(),
            cut_as: row.cut_as_label().map(|_| row.change.cut_as.token()),
            added_mm3: volume.map(|v| v.added_mm3),
            removed_mm3: volume.map(|v| v.removed_mm3),
            volume_label: row.volume_label(),
            line: row.line(),
        }
    }
}

/// S4: print one line per stock change, with its volume. The text is
/// `StockChangeRow::line`, which the GUI and MCP volume text share.
fn print_stock_changes(rows: &[rs_cam_core::session::StockChangeRow]) {
    if rows.is_empty() {
        return;
    }
    eprintln!("Stock changes ({}):", rows.len());
    for row in rows {
        eprintln!("  {}", row.line());
    }
    eprintln!();
}

// ── Main entry point ────────────────────────────────────────────────────

/// Refuse a `--skip` id that the project does not hold, and a `--setup`
/// filter that matches no setup by name or id (F014). The refusal lists the
/// valid values.
fn check_toolpath_filters(
    session: &ProjectSession,
    skip_ids: &[rs_cam_core::ToolpathId],
    setup_filter: Option<&str>,
) -> Result<()> {
    let unknown: Vec<String> = skip_ids
        .iter()
        .filter(|id| session.find_toolpath_config_by_id(**id).is_none())
        .map(|id| id.raw().to_string())
        .collect();
    if !unknown.is_empty() {
        let valid: Vec<String> = session
            .toolpath_configs()
            .iter()
            .map(|tc| tc.id.raw().to_string())
            .collect();
        anyhow::bail!(
            "--skip names no toolpath with id {}. The project holds the ids: {}",
            unknown.join(", "),
            if valid.is_empty() {
                "none".to_owned()
            } else {
                valid.join(", ")
            }
        );
    }
    if let Some(filter) = setup_filter
        && !session
            .list_setups()
            .iter()
            .any(|setup| setup.name == filter || setup.id.to_string() == filter)
    {
        let valid: Vec<String> = session
            .list_setups()
            .iter()
            .map(|setup| format!("{} (id {})", setup.name, setup.id))
            .collect();
        anyhow::bail!(
            "--setup '{filter}' matches no setup. The project holds: {}",
            valid.join(", ")
        );
    }
    Ok(())
}

/// Load the project of `input` into a session and apply the session
/// overrides of the command line: the Shapeoko kinematics preset and the
/// spindle policy. The first step of `project` and of `variants`.
///
/// # Errors
/// - when the file does not exist or does not load;
/// - when a command refuses an override.
pub(crate) fn prepare_project_session(
    input: &Path,
    inject_shapeoko_kinematics: bool,
    spindle_strategy_override: Option<rs_cam_core::feeds::SpindleStrategyKind>,
    spindle_rpm_ceiling_override: Option<u32>,
) -> Result<ProjectSession> {
    // 1. Load project into a session
    let project_path = input
        .canonicalize()
        .context(format!("Project file not found: {}", input.display()))?;
    let mut session =
        ProjectSession::load(&project_path).context("Failed to load project session")?;

    // F-036c calibration helper: project TOMLs predating F-034 carry
    // no `kinematics` block, so the modulator + kinematic integrator
    // are both no-ops. Inject the Shapeoko XXL preset so the user can
    // compare wall-clock against the integrator's prediction and
    // exercise modulation end-to-end.
    if inject_shapeoko_kinematics {
        let _ = apply_command(
            &mut session,
            Command::SetMachineKinematics(SetMachineKinematicsArgs {
                kinematics: Box::new(
                    rs_cam_core::machine::kinematics::MachineKinematics::shapeoko_xxl_stock(),
                ),
            }),
        )?;
        info!("Injected Shapeoko XXL stock kinematics into MachineProfile");
    }

    // Feeds contract P21b: the strategy token and the RPM ceiling are two
    // flat keys of the post block; each flag overrides its own key.
    if spindle_strategy_override.is_some() || spindle_rpm_ceiling_override.is_some() {
        let prev = session.post_config().spindle_policy();
        let mut post = session.post_config().clone();
        if let Some(strategy) = spindle_strategy_override {
            post.spindle_strategy = strategy;
        }
        if spindle_rpm_ceiling_override.is_some() {
            post.spindle_rpm_ceiling = spindle_rpm_ceiling_override;
        }
        let warning = post.rpm_ceiling_above_spindle(session.machine());
        let _ = apply_command(
            &mut session,
            Command::SetPostConfig(SetPostConfigArgs {
                post: Box::new(post),
            }),
        )?;
        info!(
            previous = ?prev,
            applied = ?session.post_config().spindle_policy(),
            "Overrode project spindle policy from CLI flag"
        );
        if let Some(warning) = warning {
            warn!("{warning}");
        }
    }

    info!(
        name = %session.name(),
        tools = session.list_tools().len(),
        models_loaded = true,
        setups = session.setup_count(),
        "Loaded project"
    );
    Ok(session)
}

/// The skip ids of a run: `skip_ids`, and with a setup filter each
/// toolpath of every setup that the filter does not name (the rule of
/// `project --setup`).
///
/// # Errors
/// F014: a skip id or a setup filter that names nothing
/// ([`check_toolpath_filters`]).
pub(crate) fn skip_ids_with_setup_filter(
    session: &ProjectSession,
    skip_ids: &[rs_cam_core::ToolpathId],
    setup_filter: Option<&str>,
) -> Result<Vec<rs_cam_core::ToolpathId>> {
    // F014: a skip id or a setup filter that names nothing is refused. A
    // typo used to emit the toolpath the operator asked to skip, or skip
    // every toolpath and report a clean run.
    check_toolpath_filters(session, skip_ids, setup_filter)?;

    // 2. Map setup_filter to additional skip IDs
    let mut combined_skip: Vec<rs_cam_core::ToolpathId> = skip_ids.to_vec();
    if let Some(filter) = setup_filter {
        for setup in session.list_setups() {
            let matches = setup.name == filter || setup.id.to_string() == filter;
            if !matches {
                // Gather toolpath IDs from non-matching setups
                for &tp_idx in setup.toolpath_indices() {
                    if let Some(tc) = session.toolpath_config_at(tp_idx) {
                        combined_skip.push(tc.id);
                    }
                }
                debug!(setup = %setup.name, "Skipping setup (filter)");
            }
        }
    }
    Ok(combined_skip)
}

#[expect(
    clippy::too_many_arguments,
    reason = "each parameter is one CLI flag or input, and the one caller in `main.rs` passes each by name from the parsed arguments"
)]
pub fn run_project_command(
    input: &Path,
    output_dir: &Path,
    setup_filter: Option<&str>,
    skip_ids: &[rs_cam_core::ToolpathId],
    resolution: Option<f64>,
    summary: bool,
    emit_gcode: Option<&Path>,
    feed_modulation: Option<rs_cam_core::session::FeedModulationSwitch>,
    modulation_strategy: rs_cam_core::dressup::feed_modulation::ModulationStrategy,
    modulation_feed_scale: f64,
    inject_shapeoko_kinematics: bool,
    apply_suggest: Option<Option<rs_cam_core::feeds::envelope::PickRequest>>,
    spindle_strategy_override: Option<rs_cam_core::feeds::SpindleStrategyKind>,
    spindle_rpm_ceiling_override: Option<u32>,
    sim_artifact: bool,
) -> Result<()> {
    // 1. Prepare the session.
    let mut session = prepare_project_session(
        input,
        inject_shapeoko_kinematics,
        spindle_strategy_override,
        spindle_rpm_ceiling_override,
    )?;
    let combined_skip = skip_ids_with_setup_filter(&session, skip_ids, setup_filter)?;

    // 2b. Optionally apply LUT-suggested feeds/speeds to every
    // enabled toolpath before generation. Replaces feed_rate /
    // plunge_rate / stepover / depth_per_pass / spindle_rpm (and the
    // drill peck) through core's `Command::ApplyFeeds`, the row the GUI
    // and MCP apply (F114). Mutates the in-memory session only; the
    // project TOML on disk stays unchanged.
    if let Some(pick) = apply_suggest {
        apply_suggested_feeds_to_session(&mut session, pick)?;
    }

    // 2c-4. Walk the generation plan core owns, then run the closing
    // simulation. `run_generation_plan` holds the steps; `rough-score` takes
    // the same function, so the two commands cannot walk the plan in two ways.
    let walk = run_generation_plan(
        &mut session,
        &PlanWalkOptions {
            scope: Scope::Project,
            resolution,
            skip_ids: combined_skip,
            feed_modulation,
            modulation_strategy,
            modulation_feed_scale,
            closing_simulation: true,
            skip_current: false,
            settled: None,
        },
    )?;

    // 5-11. The report.
    let _rows = report_session(
        &session,
        walk,
        &ReportOptions {
            output_dir,
            summary,
            emit_gcode,
            modulation_strategy,
            modulation_feed_scale,
            kinematics_injected: inject_shapeoko_kinematics,
            sim_artifact,
        },
    )?;
    Ok(())
}

/// The inputs of [`report_session`] that are not the session and the walk.
pub(crate) struct ReportOptions<'a> {
    /// The directory of `summary.json` and the per-toolpath files.
    pub output_dir: &'a Path,
    /// `--summary`: print the text summary on stderr.
    pub summary: bool,
    /// `--emit-gcode`: the path of the cut file. The run book goes beside
    /// it.
    pub emit_gcode: Option<&'a Path>,
    pub modulation_strategy: rs_cam_core::dressup::feed_modulation::ModulationStrategy,
    pub modulation_feed_scale: f64,
    /// `--inject-shapeoko-kinematics`, for the log line of the G-code write.
    pub kinematics_injected: bool,
    /// `--sim-artifact`: write `simulation.json`.
    pub sim_artifact: bool,
}

/// One toolpath of a report, for a caller that prints its own table
/// (`variants`). The values are the values of `summary.json`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct ReportRow {
    pub id: rs_cam_core::ToolpathId,
    pub name: String,
    pub operation: String,
    pub tool: String,
    pub move_count: usize,
    pub cutting_distance_mm: f64,
    pub rapid_distance_mm: f64,
    /// As `per_toolpath[].runtime_s` of `summary.json`.
    pub runtime_s: Option<f64>,
}

/// The report of one walked session: the collision checks, the
/// per-toolpath files, `summary.json`, the optional G-code with its run
/// book, and the `--summary` text. `project` and `variants` share it, so
/// the two commands cannot report one session in two ways.
///
/// # Errors
/// - an I/O error of a write;
/// - an emit error of the G-code export (`EmitError`), after `summary.json`
///   holds it.
pub(crate) fn report_session(
    session: &ProjectSession,
    walk: PlanWalk,
    opts: &ReportOptions<'_>,
) -> Result<Vec<ReportRow>> {
    let ReportOptions {
        output_dir,
        summary,
        emit_gcode,
        modulation_strategy,
        modulation_feed_scale,
        kinematics_injected: inject_shapeoko_kinematics,
        sim_artifact,
    } = *opts;
    let resolution_used = walk.resolution.clone();
    let resolution = resolution_used.mm;
    // The switch the run used: the stored value of the project, or off by
    // the flag. Every report below states this value, not the flag.
    let feed_modulation_used = walk.feed_modulation;
    let adaptive_feed_modulation = feed_modulation_used.state.mode().is_some();
    let blocked = walk.blocked;
    let generation_errors = walk.failed;
    let cancel = AtomicBool::new(false);

    // 5. Run collision checks per toolpath and collect results
    let tp_count = session.toolpath_count();
    let mut collision_reports: std::collections::HashMap<
        rs_cam_core::ToolpathId,
        rs_cam_core::stock::collision::CollisionReport,
    > = std::collections::HashMap::new();

    // A check that FAILED is not a check that found nothing. Before this set
    // existed, the `Err(e)` arm below logged a warning and inserted nothing,
    // both readers did `.unwrap_or(0)`, and the toolpath shipped
    // `collision_count: 0, status: "ok"` — a clean bill of health asserted
    // with no evidence, in the CLI's only machine-readable artifact.
    let mut collision_check_failed: std::collections::HashSet<rs_cam_core::ToolpathId> =
        std::collections::HashSet::new();

    // Perf W3a: the holder sweep runs ONCE. Before W3a this loop called
    // `collision_check` per toolpath, and `diagnostics()` and `triage()`
    // each ran the full sweep again over the same results. The sweep holds
    // one row per toolpath that has a result, in toolpath order, with the
    // answer `collision_check` gives for that index. The two readers below
    // take the counts of this same sweep.
    let holder_sweep = session.holder_collision_sweep(&cancel);
    let holder_counts = ProjectSession::holder_collision_counts_of(&holder_sweep);
    for (idx, tp_id, outcome) in holder_sweep {
        match outcome {
            Ok(Some(check)) => {
                if !check.collision_report.is_clear() {
                    collision_reports.insert(tp_id, check.collision_report);
                }
            }
            Ok(None) => {
                // F055: nothing to check (a 2D op with no mesh, no enabled
                // obstacle and no head band on the stock). That is expected.
            }
            Err(e) => {
                warn!(index = idx, error = %e, "Collision check failed");
                collision_check_failed.insert(tp_id);
            }
        }
    }

    // P22-0c-5 (P22-0c-4 open Q3): the per-toolpath holder count reads the
    // session door, as the project `diag` does. With a fresh simulation the
    // stock answer (`MeasuredOnStock`, the fed shank, holder and shoe
    // contacts) takes the place of the mesh workpiece hits; the obstacle
    // and stock-box hits of the report stay. `None` = the check failed.
    let holder_checks = session.holder_checks_with_stock(holder_counts.clone());
    let holder_count_of = |id: rs_cam_core::ToolpathId| -> Option<usize> {
        summary_holder_count(
            holder_checks
                .iter()
                .find(|(tp, _)| *tp == id)
                .map(|(_, check)| *check),
            collision_reports.get(&id),
            collision_check_failed.contains(&id),
        )
    };

    // 6. Create output directory
    std::fs::create_dir_all(output_dir).context(format!(
        "Failed to create output dir: {}",
        output_dir.display()
    ))?;

    // 7. Write per-toolpath JSON
    let stock_bbox = session.stock_bbox();
    let diag = session.diagnostics_with_holder_collisions(holder_counts.clone());

    for idx in 0..tp_count {
        let Some(result) = session.result_at(idx) else {
            continue;
        };
        let Some(tc) = session.toolpath_config_at(idx) else {
            continue;
        };

        // The tool name is no longer looked up here: the core diagnostic
        // resolves it from the same `tool_id` through the same session, so
        // the CLI reading it off the core record is one derivation instead of
        // two identical ones (C3).
        let col_report = collision_reports.get(&tc.id);
        let collision_count = holder_count_of(tc.id).unwrap_or(0);
        let min_safe = col_report.map(|r| r.min_safe_stickout);

        // The core per-toolpath diagnostic for this id. EVERY shared field is
        // derived THERE, so the CLI and the GUI/MCP cannot report different
        // numbers for the same run (Wave D3; structural since C3).
        //
        // Both loops are guarded by the same `results` map — the core builds
        // a diagnostic for exactly the toolpaths that have a result, which is
        // the condition this loop already `continue`d on — so a miss is
        // unreachable. It is warned rather than defaulted because a silently
        // half-populated record is the failure mode D3 was cleaning up.
        let Some(core_diag) = diag.per_toolpath.iter().find(|d| d.toolpath_id == tc.id) else {
            warn!(
                toolpath = %tc.name,
                "No core diagnostic for a toolpath that has a result — skipping its JSON record"
            );
            continue;
        };

        let diagnostic = ToolpathDiagnostic::from_core(
            core_diag,
            result.debug_trace.as_ref(),
            result.semantic_trace.as_deref(),
            collision_count,
            min_safe,
        );

        let file_name = format!(
            "tp_{}_{}.json",
            tc.id,
            tc.name.replace(
                |c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_',
                "_"
            )
        );
        let file_path = output_dir.join(file_name);
        let json = serde_json::to_string_pretty(&diagnostic)
            .context("Failed to serialize toolpath diagnostic")?;
        std::fs::write(&file_path, json)
            .context(format!("Failed to write {}", file_path.display()))?;
        debug!(path = %file_path.display(), "Wrote toolpath diagnostic");
    }

    // 8. Write simulation.json, only on `--sim-artifact` (default off, as
    // the GUI cut-trace file). The file is gigabytes on a large project.
    if !sim_artifact {
        info!("simulation.json not written; pass --sim-artifact to write it");
    } else if let Some(sim_result) = session.simulation_result()
        && let Some(trace) = &sim_result.cut_trace
    {
        let included_ids: Vec<rs_cam_core::ToolpathId> = (0..tp_count)
            .filter(|idx| session.result_at(*idx).is_some())
            .filter_map(|idx| session.toolpath_config_at(idx).map(|tc| tc.id))
            .collect();

        let sim_artifact = SimulationCutArtifact::new(
            resolution,
            resolution.max(0.25),
            [stock_bbox.min.x, stock_bbox.min.y, stock_bbox.min.z],
            [stock_bbox.max.x, stock_bbox.max.y, stock_bbox.max.z],
            included_ids,
            serde_json::json!({ "project": session.name() }),
            // G-SIMMEM: share the trace (no deep copy) and stream the
            // JSON (no multi-GB string); the bytes are unchanged.
            std::sync::Arc::clone(trace),
        );

        let sim_path = output_dir.join("simulation.json");
        rs_cam_core::stock::simulation_cut::write_simulation_cut_artifact_to(
            &sim_path,
            &sim_artifact,
        )
        .context(format!("Failed to write {}", sim_path.display()))?;
        info!(path = %sim_path.display(), "Wrote simulation artifact");
    }

    // 9. Write summary.json
    let total_cutting: f64 = diag
        .per_toolpath
        .iter()
        .map(|d| d.cutting_distance_mm)
        .sum();
    let total_rapid: f64 = diag.per_toolpath.iter().map(|d| d.rapid_distance_mm).sum();

    // Gather collision counts including holder checks
    let total_collision_count: usize = diag
        .per_toolpath
        .iter()
        .filter_map(|d| holder_count_of(d.toolpath_id))
        .sum();

    // The per-toolpath cycle time, from the core door. A nominal feed of 0
    // closes the distance-over-feed arm, so a toolpath with no simulated
    // evidence gives `None`.
    let cycle_time_of = |id: rs_cam_core::ToolpathId| -> Option<(f64, &'static str)> {
        let trace = session
            .simulation_result()
            .and_then(|sim| sim.cut_trace.as_deref());
        let time = rs_cam_core::session::toolpath_cycle_time(trace, id, 0.0, 0.0);
        time.basis.map(|basis| (time.seconds, basis.qualifier()))
    };
    // The run order of the session: the setup order, then the toolpath
    // order of each setup (`toolpath_indices`). `generation_plan::plan`
    // and the G-code export use this order. The core diagnostics hold the
    // order of the stored toolpath list, where `AddToolpath` puts a new
    // operation at the end and `ReorderToolpath` changes only the setup
    // order. A row with no setup goes last.
    let run_position: std::collections::HashMap<rs_cam_core::ToolpathId, usize> = session
        .list_setups()
        .iter()
        .flat_map(|setup| setup.toolpath_indices().iter())
        .filter_map(|&index| session.toolpath_config_at(index).map(|tc| tc.id))
        .enumerate()
        .map(|(position, id)| (id, position))
        .collect();
    let mut in_run_order: Vec<&rs_cam_core::session::ToolpathDiagnostic> =
        diag.per_toolpath.iter().collect();
    in_run_order.sort_by_key(|d| {
        run_position
            .get(&d.toolpath_id)
            .copied()
            .unwrap_or(usize::MAX)
    });
    let rows: Vec<ReportRow> = in_run_order
        .iter()
        .map(|d| ReportRow {
            id: d.toolpath_id,
            name: d.name.clone(),
            operation: d.operation_type.clone(),
            tool: d.tool_name.clone(),
            move_count: d.move_count,
            cutting_distance_mm: d.cutting_distance_mm,
            rapid_distance_mm: d.rapid_distance_mm,
            runtime_s: cycle_time_of(d.toolpath_id).map(|(seconds, _)| seconds),
        })
        .collect();

    let per_toolpath: Vec<ToolpathSummaryEntry> = in_run_order
        .iter()
        .map(|d| {
            // Three states, not two. A failed check is neither clear nor
            // dirty, and it must not read as either.
            let holder_collisions = holder_count_of(d.toolpath_id);
            let status = match holder_collisions {
                None => "collision_check_failed",
                Some(h) if h + d.rapid_collision_count > 0 => "error",
                Some(_) => "ok",
            };
            ToolpathSummaryEntry {
                id: d.toolpath_id,
                name: d.name.clone(),
                operation: d.operation_type.clone(),
                status: status.to_owned(),
                move_count: d.move_count,
                // Carries the absence through. `total_collisions` no longer
                // exists as a bare sum, because a sum cannot say "not checked".
                collision_count: holder_collisions.map(|h| h + d.rapid_collision_count),
                // K7 (feeds contract P9): the lineage records the measured
                // placement when the run's trace is fresh.
                lineage: session
                    .find_toolpath_config_by_id(d.toolpath_id)
                    .and_then(|(index, _)| {
                        session.lineage_measured(
                            index,
                            session
                                .simulation_result()
                                .and_then(|sim| sim.cut_trace.as_deref()),
                        )
                    })
                    .map(|l| l.to_json()),
                limit_rows: session
                    .find_toolpath_config_by_id(d.toolpath_id)
                    .and_then(|(index, _)| {
                        session.limit_rows(
                            index,
                            session
                                .simulation_result()
                                .and_then(|sim| sim.cut_trace.as_ref()),
                        )
                    })
                    .map(|rows| rows.verdict())
                    .unwrap_or_default(),
                emitted_feeds: session
                    .find_toolpath_config_by_id(d.toolpath_id)
                    .and_then(|(index, _)| session.emitted_feeds(index)),
                emitted_feeds_warning: session
                    .find_toolpath_config_by_id(d.toolpath_id)
                    .and_then(|(index, _)| session.emitted_feeds(index))
                    .and_then(|feeds| feeds.above_stated_warning()),
                runtime_s: cycle_time_of(d.toolpath_id).map(|(seconds, _)| seconds),
                runtime_basis: cycle_time_of(d.toolpath_id).map(|(_, basis)| basis),
            }
        })
        .collect();

    // The page-one answer, from the SAME `ProjectSession::simulation_triage`
    // the GUI panel, the MCP `get_diagnostics` response and narration read
    // (census §4 acceptance bar). Printed before the verdict line so the
    // reader sees the classes — safety, then actions, then a bounded
    // advisory list that says how much it withheld — rather than a single
    // string plus an unbounded pile of runs.
    print_triage_report(
        &session.triage_with_holder_collisions(holder_counts),
        diag.cut_metrics_not_measured
            .map(rs_cam_core::session::CutMetricsNotMeasured::as_str),
    );
    let stock_change_rows = session.stock_change_rows();
    print_stock_changes(&stock_change_rows);

    // **Checkpoint K (g2), 2026-08-13 — every verdict this command
    // reports names the operating point it was taken at.**
    //
    // A `Within` / `Exceeds` verdict is a statement about a feed, and
    // adaptive feed modulation rewrites feeds move by move before the
    // gates see them — A-5 measured `ConstrainedMax` rewriting 100 % of
    // moves on the DropCutter fixtures and landing the observation
    // exactly on the band maximum. A verdict that does not say whether
    // modulation ran is not reproducible, and until (g1) the CLI and the
    // GUI silently disagreed about it for the same project.
    //
    // Printed on stderr beside the verdict AND carried on summary.json,
    // so a script that only reads the JSON is not the one reader left
    // guessing.
    let modulation_state = {
        use rs_cam_core::session::FeedModulationSwitch;
        let from = match feed_modulation_used.source {
            "override" => "--feed-modulation",
            _ => "the project file",
        };
        match feed_modulation_used.state {
            FeedModulationSwitch::Off => format!("off ({from})"),
            FeedModulationSwitch::CapOnly => format!(
                "cap only ({from}; {modulation_strategy:?}, feed scale \
                 {modulation_feed_scale:.2}; no feed raised)"
            ),
            FeedModulationSwitch::Full => format!(
                "full ({from}; {modulation_strategy:?}, feed scale {modulation_feed_scale:.2})"
            ),
        }
    };

    // F113: the project verdict is core's, the one ladder MCP and the GUI
    // read. The CLI had its own copy of the ladder.
    let verdict = diag.verdict();

    // CMP-25: the default-findings validator, on the one artifact a batch run
    // leaves behind. The adapter already turns these into `Diagnostic`s for
    // the GUI and MCP; the CLI simply had no call.
    let default_findings = rs_cam_core::compute::validate::validate_stale_defaults(session);
    if !default_findings.is_empty() {
        for finding in &default_findings {
            warn!(
                toolpath = %finding.toolpath_name,
                rule = finding.rule_id.id(),
                "parameter still at a default that does not suit it: {} — {}",
                finding.title,
                finding.detail
            );
        }
    }

    // 9. Optional G-code emit (F-036c calibration helper), through the one
    // core door (F067): the machine-safety pass and the rapid rewrite run
    // as in the GUI. K6 (ruling Q6): no finding refuses; the warnings go
    // into the program header and `summary.json`. Only an emit error
    // (`EmitError`) stops the file, and it is still on record.
    let gcode_emit: Option<(&Path, CheckedExport)> = emit_gcode.map(|path| {
        let trace = session
            .simulation_result()
            .and_then(|s| s.cut_trace.as_deref());
        (
            path,
            session.export_gcode_checked(trace).map(|exported| {
                let (_, summary) = report_export_checks(exported.clone());
                (exported, summary)
            }),
        )
    });
    let gcode_export_summary = gcode_emit.as_ref().map(|(_, result)| match result {
        Ok((_, summary)) => summary.clone(),
        Err(refusal) => GcodeExportSummary::refused(refusal),
    });

    let project_summary = ProjectSummary {
        project: session.name().to_owned(),
        setup_count: session.setup_count().max(1),
        toolpath_count: diag.per_toolpath.len(),
        total_cutting_distance_mm: total_cutting,
        total_rapid_distance_mm: total_rapid,
        total_runtime_s: diag.total_runtime_s,
        air_cut_pct_of_total_runtime: diag.air_cut_pct_of_total_runtime,
        air_cut_pct_of_cutting_time: diag.air_cut_pct_of_cutting_time,
        average_engagement: diag.average_engagement,
        cut_metrics_not_measured: diag.cut_metrics_not_measured,
        collision_count: total_collision_count,
        // The denominator for `collision_count`. Non-zero means that count is
        // a sum over SOME toolpaths, not all of them.
        collision_checks_failed: collision_check_failed.len(),
        rapid_collision_count: diag.rapid_collision_count,
        default_findings,
        awaiting_prior_stock: blocked,
        generation_errors,
        simulation_resolution: resolution_used,
        per_toolpath,
        verdict,
        adaptive_feed_modulation,
        modulation_state: modulation_state.clone(),
        feed_modulation: feed_modulation_used,
        stock_changes: stock_change_rows
            .iter()
            .map(StockChangeSummaryEntry::of)
            .collect(),
        gcode_export: gcode_export_summary,
        display_degrade: session
            .simulation_result()
            .and_then(|result| result.display_degrade)
            .map(|degrade| DisplayDegradeSummary {
                stride: degrade.stride,
                message: degrade.describe(),
            }),
    };

    let summary_path = output_dir.join("summary.json");
    let summary_json =
        serde_json::to_string_pretty(&project_summary).context("Failed to serialize summary")?;
    std::fs::write(&summary_path, summary_json)
        .context(format!("Failed to write {}", summary_path.display()))?;
    info!(path = %summary_path.display(), "Wrote project summary");

    // 10. Write the G-code, or fail with the refusal. Then write the run
    // book beside it (`export::runbook`), as the GUI and MCP export do.
    let mut run_book_paths: Option<rs_cam_core::export::artifact_io::RunBookPaths> = None;
    if let Some((gcode_path, result)) = gcode_emit {
        let (exported, _) = result.map_err(|refusal| anyhow::anyhow!("Emit G-code: {refusal}"))?;
        std::fs::write(gcode_path, &exported.gcode)
            .context(format!("Failed to write {}", gcode_path.display()))?;
        info!(
            path = %gcode_path.display(),
            bytes = exported.gcode.len(),
            modulated = adaptive_feed_modulation,
            kinematics_injected = inject_shapeoko_kinematics,
            "Wrote G-code"
        );
        let paths = write_run_book(session, &exported, gcode_path)?;
        info!(page = %paths.page.display(), split_files = paths.split_files.len(), "Wrote run book");
        run_book_paths = Some(paths);
    }

    // 11. Print human-readable summary
    if summary {
        eprintln!("\n=== Project Diagnostics: {} ===", session.name());
        // U2: the time comes from the cut trace. Without a trace it is NOT
        // MEASURED, and the line says why rather than "Time: 0s".
        let time = diag.total_runtime_s.map_or_else(
            || "NOT MEASURED".to_owned(),
            |seconds| format!("{seconds:.0}s"),
        );
        eprintln!(
            "Toolpaths: {}  |  Cutting: {:.0}mm  |  Rapid: {:.0}mm  |  Time: {time}",
            diag.per_toolpath.len(),
            total_cutting,
            total_rapid,
        );
        // Sim perf item C: the display stride of the closing simulation.
        if let Some(degrade) = &project_summary.display_degrade {
            eprintln!("{}", degrade.message);
        }
        if let Some(reason) = diag.cut_metrics_not_measured {
            eprintln!("Cut metrics NOT MEASURED: {reason}");
        }

        // Print engagement + peak COMMANDED advance/tooth from the sim trace.
        // `peak_chipload_mm_per_tooth` is a per-sample peak of the commanded
        // value, not the gate statistic and not a chip thickness (A-1 census
        // row N7). Named accordingly since 2026-08-08; the number is unchanged.
        if let Some(sim_result) = session.simulation_result()
            && let Some(trace) = &sim_result.cut_trace
        {
            eprintln!(
                "Air cutting: {}% of total runtime  |  Avg engagement: {}  |  \
                 Peak commanded advance/tooth: {:.3} mm/tooth",
                fmt_opt(diag.air_cut_pct_of_total_runtime, 1),
                fmt_opt(diag.average_engagement, 2),
                trace.summary.peak_chipload_mm_per_tooth,
            );
        }

        // Phase 4 — the kinematic reading, from the session's single
        // producer (the same one that fills the tool-load verdict slot and
        // feeds the triage), so the CLI cannot report a different trapezoid
        // from the GUI for the same project.
        let kinematics = session.kinematic_utilizations(
            session
                .simulation_result()
                .and_then(|sim| sim.cut_trace.as_deref()),
        );
        for entry in &project_summary.per_toolpath {
            let status_icon = if entry.status == "ok" { " " } else { "!" };
            // "not checked" is not "0 collisions". The operator reads this
            // line, so it must not round an absent check down to a clean one.
            let collisions = match entry.collision_count {
                Some(n) => format!("{n} collisions"),
                None => "collisions NOT CHECKED".to_owned(),
            };
            eprintln!(
                "  [{status_icon}] #{} {} ({}) — {} moves, {collisions}",
                entry.id, entry.name, entry.operation, entry.move_count,
            );
            if let Some(util) = kinematics.get(&entry.id)
                && let Some(line) = kinematics_report_line(util)
            {
                eprintln!("      {line}");
            }
            // P30-1: the feeds that an export emits now (the core line).
            if let Some(feeds) = entry.emitted_feeds.as_ref() {
                eprintln!("      feeds {}", feeds.line());
            }
            // Operator ruling 2026-11-15: a feed above the stated feed is
            // a warning (the core text).
            if let Some(warning) = entry.emitted_feeds_warning.as_ref() {
                eprintln!("      WARNING {warning}");
            }
        }
        // G-FAILEDOP: an operation that did not generate has no row above.
        for failed in &project_summary.generation_errors {
            eprintln!(
                "  [!] #{} {} — generation FAILED: {}",
                failed.toolpath_id.raw(),
                failed.name,
                failed.error
            );
        }
        eprintln!("Adaptive feed modulation: {modulation_state}");
        // F113: the exhaustive match gives the mark of each arm, the same
        // mark the per-toolpath lines use. A new arm does not compile here
        // until this surface says how it prints it.
        let verdict_mark = match verdict {
            rs_cam_core::session::ProjectVerdict::Unknown { .. }
            | rs_cam_core::session::ProjectVerdict::Collisions { .. }
            | rs_cam_core::session::ProjectVerdict::RapidCollisions { .. }
            | rs_cam_core::session::ProjectVerdict::HighAirCut { .. } => "!",
            rs_cam_core::session::ProjectVerdict::Ok => " ",
        };
        eprintln!("Verdict: [{verdict_mark}] {}", verdict.headline());
        eprintln!("Output: {}", output_dir.display());
        if let Some(paths) = run_book_paths.as_ref() {
            eprintln!("Run book: {}", paths.page.display());
            if let Some(dir) = paths.split_dir.as_ref() {
                eprintln!(
                    "Programs by tool: {} ({} files)",
                    dir.display(),
                    paths.split_files.len()
                );
            }
        }
    }

    Ok(rows)
}

/// Write the run book of one CLI export beside the cut file `program`
/// (`export::runbook::build`, the door the GUI and MCP job take). The run
/// book reads the simulation that the export read: its trace, the
/// toolpath of each boundary and the checkpoints. The emitted set is the
/// core export scope: each enabled toolpath with a result.
///
/// # Errors
/// The first I/O error of the write.
fn write_run_book(
    session: &rs_cam_core::session::ProjectSession,
    exported: &rs_cam_core::gcode::ExportedGcode,
    program: &Path,
) -> Result<rs_cam_core::export::artifact_io::RunBookPaths> {
    use rs_cam_core::export::runbook;
    let emitted = session
        .export_scope(
            0..session.toolpath_configs().len(),
            |idx| session.result_at(idx).is_some(),
            |_| String::new(),
        )
        .emitted;
    let sim = session.simulation_result();
    let sim_trace = sim.and_then(|s| s.cut_trace.as_deref());
    let boundary_ids: Vec<rs_cam_core::ids::ToolpathId> = sim
        .map(|s| s.boundaries.iter().map(|b| b.id).collect())
        .unwrap_or_default();
    let checkpoints = sim.map_or(&[][..], |s| s.checkpoints.as_slice());
    let program_file = program.file_name().map_or_else(
        || "program.nc".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let book = runbook::build(
        session,
        &runbook::RunBookRequest {
            exported,
            emitted: &emitted,
            sim_trace,
            boundary_ids: &boundary_ids,
            checkpoints,
            program_file: &program_file,
            date: runbook::today_utc(),
            options: runbook::RunBookOptions::default(),
        },
    );
    book.write_beside(program).context(format!(
        "Failed to write the run book beside {}",
        program.display()
    ))
}

/// Iterate every enabled toolpath in the session and apply core's
/// `Command::ApplyFeeds` (F114) — the row the GUI card and the MCP
/// `apply_feeds` tool apply, so the three surfaces write the same
/// configuration for the same state. K2b (feeds contract P5): with `pick:
/// None` the row writes the speeds for the cut each op keeps; with a pick it
/// writes that envelope point first (`--apply-suggest-pick proposal`).
/// Mutates the session in place; does NOT write back to the project file.
/// Prints a before→after table to stderr so the operator can see what
/// shifted, and each Unsourced rule or outside-envelope warning the apply
/// filed.
fn apply_suggested_feeds_to_session(
    session: &mut ProjectSession,
    pick: Option<rs_cam_core::feeds::envelope::PickRequest>,
) -> Result<()> {
    // F114: before this the CLI ran `suggest_for_operation` and stamped
    // the provenance by hand, the GUI and MCP ran `suggest::apply` with
    // no stock slot and no drill defaults, and a Drill or
    // AlignmentPinDrill `peck_depth` differed by surface. One row now.
    let indices: Vec<usize> = session
        .toolpath_configs()
        .iter()
        .enumerate()
        .filter(|(_, tc)| tc.enabled)
        .map(|(idx, _)| idx)
        .collect();

    eprintln!("\n=== Applying LUT-suggested feeds/speeds ===");
    eprintln!(
        "{:<3} {:<32} {:>10} {:>10} {:>10} {:>10} {:>8}",
        "id", "name", "feed", "plunge", "stepover", "dpp", "rpm"
    );

    for idx in indices {
        let Some(before) = session.toolpath_configs().get(idx).cloned() else {
            continue;
        };
        let outcome = apply_command(
            session,
            Command::ApplyFeeds(rs_cam_core::session::ApplyFeedsArgs {
                index: idx,
                pick,
                explored: None,
            }),
        );
        match outcome {
            Ok(effects) => {
                for w in &effects.feeds_warnings {
                    let row = rs_cam_core::feeds::rationale::SuggestRationale::from_warnings(
                        std::slice::from_ref(w),
                    );
                    for entry in row.entries {
                        warn!(toolpath_id = before.id.raw(), "{}", entry.message());
                    }
                }
            }
            Err(SessionError::FeedsRefused(e)) => {
                warn!(
                    toolpath_id = before.id.raw(),
                    tool_id = ?before.tool_id,
                    error = %e,
                    "Suggest refused this toolpath, leaving existing values"
                );
                continue;
            }
            Err(SessionError::ToolNotFound(_) | SessionError::NoTool { .. }) => {
                warn!(
                    toolpath_id = before.id.raw(),
                    tool_id = ?before.tool_id,
                    "Tool not found, skipping suggest"
                );
                continue;
            }
            Err(e) => return Err(e.into()),
        }
        let Some(after) = session.toolpath_configs().get(idx) else {
            continue;
        };

        eprintln!(
            "{:<3} {:<32} {:>10} {:>10} {:>10} {:>10} {:>8}",
            after.id,
            truncate(&after.name, 32),
            format!(
                "{}→{}",
                rate_cell(before.operation.feed_rate()),
                rate_cell(after.operation.feed_rate())
            ),
            format!(
                "{}→{}",
                rate_cell(before.operation.plunge_rate()),
                rate_cell(after.operation.plunge_rate())
            ),
            format!(
                "{}→{}",
                fmt_opt(before.operation.stepover(), 2),
                fmt_opt(after.operation.stepover(), 2)
            ),
            format!(
                "{}→{}",
                fmt_opt(before.operation.depth_per_pass(), 2),
                fmt_opt(after.operation.depth_per_pass(), 2)
            ),
            format!(
                "{}→{}",
                fmt_opt_u32(before.operation.spindle_rpm()),
                fmt_opt_u32(after.operation.spindle_rpm())
            ),
        );
    }
    eprintln!();
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        let cut: String = s.chars().take(n.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

fn fmt_opt(v: Option<f64>, p: usize) -> String {
    match v {
        Some(x) => format!("{:.*}", p, x),
        None => "-".to_owned(),
    }
}

fn fmt_opt_u32(v: Option<u32>) -> String {
    match v {
        Some(x) => x.to_string(),
        None => "-".to_owned(),
    }
}

/// Phase 4 — the two-sided kinematic reading for one toolpath, or `None`
/// when nothing was measurable.
///
/// Both sides carry equal weight, and each half is guarded on its own
/// `Option`: headroom ("feed-bound, so a feed rise lands time") and
/// over-command ("machine-bound, and a plunge-class descent outruns the op's
/// own plunge rate"). A metric that was not measured is OMITTED — this
/// function never prints a zero for an absent reading, because a zero
/// utilization and an unmeasured utilization are opposite facts.
fn kinematics_report_line(
    util: &rs_cam_core::machine::kinematic_utilization::ToolpathKinematicUtilization,
) -> Option<String> {
    let mut bound: Vec<String> = Vec::new();
    if let Some(bindings) = util.bindings.as_ref() {
        let mut feed = format!("{:.0}% feed-bound", bindings.feed_bound * 100.0);
        // The PRECOMPUTED field. This path is one-shot, not a render loop,
        // but the field is also the only headroom reading that survives
        // serialisation — `moves` is `#[serde(skip)]` — so every surface
        // reads the same one.
        if let Some(headroom) = util.headroom_at_1_30 {
            feed.push_str(&format!(" → +{:.0}% at ×1.30", headroom * 100.0));
        }
        bound.push(feed);
        bound.push(format!(
            "{:.0}% machine-bound",
            bindings.machine_bound * 100.0
        ));
    }
    let mut plunge: Option<String> = None;
    if util.plunge_is_measured()
        && let Some(ratio) = util.plunge.peak_ratio
    {
        plunge = Some(format!("plunge peak {ratio:.1}× plunge rate"));
    }
    let mut utilization: Option<f64> = None;
    if util.is_measured() {
        utilization = util.utilization;
    }
    if utilization.is_none() && bound.is_empty() && plunge.is_none() {
        return None;
    }

    let mut line = match utilization {
        Some(u) => format!("kinematics: {:.0}% of commanded", u * 100.0),
        // The utilization itself was not measurable; the binding split or
        // the plunge reading still may be, and saying which one is missing
        // beats printing a zero that reads as a measurement.
        None => "kinematics: utilization not measured".to_owned(),
    };
    let mut detail = bound.join(", ");
    if let Some(plunge) = plunge {
        if !detail.is_empty() {
            detail.push_str("; ");
        }
        detail.push_str(&plunge);
    }
    if !detail.is_empty() {
        line.push_str(&format!(" ({detail})"));
    }
    // Phase 3 — say WHICH feeds were read. The modulator runs after a
    // simulation, so before one this whole line describes the plan, not the
    // motion the post-processor emits (`feedback_measure_emitted_motion`).
    line.push_str(&format!(" ({})", util.feeds_provenance.qualifier()));
    Some(line)
}

/// Render the shared [`SimulationTriage`] contract.
///
/// The census found five surfaces each assembling, ranking and truncating
/// the issue channel their own way. This one renders the shared object and
/// adds nothing of its own — including the truncation notice, which comes
/// from `Bounded` rather than from a local `.take(10)` that forgets to say
/// so (R-6's defect, one layer up).
///
/// `cut_metrics_not_measured` is core's reason when the run kept no cut
/// trace. The triage is then empty, so its counts are NOT MEASURED, not 0.
fn print_triage_report(
    triage: &rs_cam_core::stock::sim_triage::SimulationTriage,
    cut_metrics_not_measured: Option<&str>,
) {
    use rs_cam_core::stock::sim_measurability::Measurability;

    // Measurability first: it qualifies everything below it.
    let unmeasured: Vec<_> = triage
        .measurability
        .entries
        .iter()
        .filter(|e| matches!(e.measurability, Measurability::NotMeasurable(_)))
        .collect();
    if !unmeasured.is_empty() {
        eprintln!("Measurability:");
        for e in &unmeasured {
            let reason = e
                .measurability
                .reason()
                .map(|r| r.describe())
                .unwrap_or_default();
            eprintln!(
                "  NOT MEASURED  {} on toolpath {} — {reason}",
                e.metric.label(),
                e.toolpath_id.raw()
            );
        }
        eprintln!();
    }

    if !triage.safety.is_empty() {
        eprintln!("Safety ({}):", triage.safety.len());
        for f in &triage.safety {
            eprintln!("  {}", f.diagnostic.message);
        }
        eprintln!();
    }

    if !triage.actions.is_empty() {
        eprintln!("Act on ({}):", triage.actions.len());
        for f in &triage.actions {
            eprintln!("  {}", f.diagnostic.message);
        }
        eprintln!();
    }

    if !triage.advisories.items.is_empty() {
        eprintln!("Advisories:");
        for f in &triage.advisories.items {
            let seen = if f.occurrences > 1 {
                format!(" (x{})", f.occurrences)
            } else {
                String::new()
            };
            eprintln!("  {}{seen}", f.diagnostic.message);
        }
        if triage.advisories.truncated {
            eprintln!("  ... {} more not shown", triage.advisories.hidden());
        }
        eprintln!();
    }

    // The class-D tallies, demoted to a footer and each named for the
    // population it counts — the 43x gap the census measured is visible here
    // instead of inferable.
    //
    // U2 (2026-10-01): without a cut trace the triage is the empty default,
    // and "0 samples" reads as a measured, clean run. Print the reason.
    if let Some(reason) = cut_metrics_not_measured {
        eprintln!("Counts: NOT MEASURED ({reason})");
        eprintln!();
        return;
    }
    let c = &triage.counts;
    eprintln!(
        "Counts: {} samples | {} flagged-air + {} flagged-low (per SAMPLE) | \
         {} issue runs (COALESCED, the legacy \"issue_count\") | {} hotspots",
        c.samples_total,
        c.flagged_samples_air,
        c.flagged_samples_low,
        c.issue_segments,
        c.hotspots_total
    );
    eprintln!();
}

/// A feed cell of the apply table: the rate, or `unset` (S11).
fn rate_cell(rate: Option<f64>) -> String {
    rate.map_or_else(|| "unset".to_owned(), |r| format!("{r:.0}"))
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    /// A core diagnostic with every field distinguishable, so a mis-wired
    /// field shows up as a wrong VALUE and not just a wrong key.
    fn core_diagnostic() -> rs_cam_core::session::ToolpathDiagnostic {
        rs_cam_core::session::ToolpathDiagnostic {
            toolpath_id: rs_cam_core::ToolpathId::from_raw(7),
            name: "Finish pass".to_owned(),
            operation_type: "Waterline".to_owned(),
            op_kind: "waterline".to_owned(),
            tool_name: "Ø1 tapered ball".to_owned(),
            move_count: 1234,
            cutting_distance_mm: 5678.25,
            rapid_distance_mm: 90.5,
            collision_count: Some(3),
            rapid_collision_count: 2,
            truncated_core_mm2: Some(12.5),
            untouched_material_mm2: Some(9.75),
            reached_uncut_estimate_mm2: Some(1.5),
            unmachined_band_area_mm2: Some(3.25),
            tip_float_points: Some(4),
            max_tip_float_mm: Some(0.125),
            // Populated, and with five DISTINCT counters, so the nested
            // object's shape and field order are pinned below — not just the
            // fact that a key exists.
            monotone_cells: Some(rs_cam_core::finish::unified_finish::MonotoneCellTotals {
                regions: 11,
                regions_rotated: 5,
                cells_emitted: 23,
                membership_fallbacks: 2,
                empty_fallbacks: 1,
            }),
            // G-RESTRES: a rest record, so its shape is pinned below.
            source_stock: Some(rs_cam_core::compute::source_stock::SourceStockWire {
                cell_mm: 0.25,
                stock_digest: Some("00000000000000ab".to_owned()),
                after: vec![rs_cam_core::compute::source_stock::SourceEntryWire {
                    id: rs_cam_core::ToolpathId::from_raw(3),
                    output: "00000000000000cd".to_owned(),
                }],
                stock_changes: Vec::new(),
            }),
            // P22-0c-3 (Q6): a zone count, so its shape is pinned below.
            contact_zones: Some(std::collections::BTreeMap::from([("flute_top", 2)])),
        }
    }

    /// S4: a rest record whose stock holds a stock change lists it under
    /// `source_stock.stock_changes`, after `after`. The byte pin above has
    /// no stock change, and an empty list writes no key, so its bytes stay.
    #[test]
    fn a_source_record_lists_its_stock_changes_s4() {
        let mut core = core_diagnostic();
        if let Some(source) = core.source_stock.as_mut() {
            source.stock_changes = vec![rs_cam_core::compute::source_stock::StockChangeEntryWire {
                setup_id: rs_cam_core::ids::SetupId::from_raw(1),
                id: rs_cam_core::ids::StockChangeId::from_raw(2),
                effect: "00000000000000ef".to_owned(),
            }];
        }
        let record = ToolpathDiagnostic::from_core(&core, None, None, 3, Some(21.5));
        let json = serde_json::to_value(&record).unwrap();
        assert_eq!(
            json.pointer("/source_stock/stock_changes"),
            Some(&serde_json::json!([
                { "setup_id": 1, "id": 2, "effect": "00000000000000ef" }
            ])),
            "{json}"
        );
    }

    /// C3 byte-stability sentry.
    ///
    /// This record's key names are a compatibility surface — the doc comment
    /// on [`ToolpathDiagnostic`] says existing scripts read `toolpath_name`
    /// and `tool`, which is precisely why it could not simply become the core
    /// struct. Pinning the serialized bytes is what let the derivation be
    /// rebuilt underneath without asking the wire to move.
    ///
    /// Captured from the pre-C3 struct and asserted unchanged after it became
    /// a view. If a future field is added, add it here in the same edit — a
    /// key appearing in output but not in this string is a wire change nobody
    /// declared.
    #[test]
    fn the_per_toolpath_json_is_byte_stable() {
        let core = core_diagnostic();
        let record = ToolpathDiagnostic::from_core(&core, None, None, 3, Some(21.5));
        let json = serde_json::to_string_pretty(&record).unwrap();
        let expected = r#"{
  "toolpath_id": 7,
  "toolpath_name": "Finish pass",
  "operation_type": "Waterline",
  "op_kind": "waterline",
  "tool": "Ø1 tapered ball",
  "move_count": 1234,
  "cutting_distance_mm": 5678.25,
  "rapid_distance_mm": 90.5,
  "debug_trace": null,
  "semantic_trace": null,
  "collision_count": 3,
  "rapid_collision_count": 2,
  "min_safe_stickout": 21.5,
  "truncated_core_mm2": 12.5,
  "untouched_material_mm2": 9.75,
  "reached_uncut_estimate_mm2": 1.5,
  "unmachined_band_area_mm2": 3.25,
  "tip_float_points": 4,
  "max_tip_float_mm": 0.125,
  "monotone_cells": {
    "regions": 11,
    "regions_rotated": 5,
    "cells_emitted": 23,
    "membership_fallbacks": 2,
    "empty_fallbacks": 1
  },
  "source_stock": {
    "cell_mm": 0.25,
    "stock_digest": "00000000000000ab",
    "after": [
      {
        "id": 3,
        "output": "00000000000000cd"
      }
    ]
  },
  "contact_zones": {
    "flute_top": 2
  }
}"#;
        assert_eq!(json, expected, "CLI per-toolpath JSON wire changed");
    }

    /// The `null`-means-not-measured contract survives the view: an operation
    /// that measured nothing must emit `null`, never `0`.
    #[test]
    fn unmeasured_channels_stay_null() {
        let core = rs_cam_core::session::ToolpathDiagnostic {
            truncated_core_mm2: None,
            untouched_material_mm2: None,
            reached_uncut_estimate_mm2: None,
            unmachined_band_area_mm2: None,
            tip_float_points: None,
            max_tip_float_mm: None,
            monotone_cells: None,
            source_stock: None,
            contact_zones: None,
            ..core_diagnostic()
        };
        let record = ToolpathDiagnostic::from_core(&core, None, None, 0, None);
        let json = serde_json::to_string(&record).unwrap();
        for key in [
            "truncated_core_mm2",
            "untouched_material_mm2",
            "reached_uncut_estimate_mm2",
            "unmachined_band_area_mm2",
            "tip_float_points",
            "max_tip_float_mm",
            "min_safe_stickout",
            // C2 follow-up 2: `null` = the decomposition did not run. A
            // zeroed object would say it ran and fell back nowhere.
            "monotone_cells",
            // G-RESTRES: `null` = the operation read no simulated stock.
            "source_stock",
            // P22-0c-3: `null` = no simulation evidence.
            "contact_zones",
        ] {
            assert!(
                json.contains(&format!("\"{key}\":null")),
                "{key} must serialise as null, not 0:\n{json}"
            );
        }
    }

    /// F014: a `--skip` id or a `--setup` filter that names nothing is
    /// refused before any toolpath generates.
    #[test]
    fn f014_an_unknown_skip_id_or_setup_is_refused() {
        let session = rs_cam_core::session::ProjectSession::new_empty();
        let err =
            super::check_toolpath_filters(&session, &[rs_cam_core::ToolpathId::from_raw(7)], None)
                .err()
                .map(|e| e.to_string());
        assert!(
            err.as_deref().is_some_and(|e| e.contains("id 7")),
            "{err:?}"
        );
        let err = super::check_toolpath_filters(&session, &[], Some("no such setup"))
            .err()
            .map(|e| e.to_string());
        assert!(
            err.as_deref().is_some_and(|e| e.contains("no such setup")),
            "{err:?}"
        );
        assert!(super::check_toolpath_filters(&session, &[], None).is_ok());
        let setup = session.list_setups().first().unwrap();
        let (name, id) = (setup.name.clone(), setup.id.to_string());
        assert!(super::check_toolpath_filters(&session, &[], Some(&name)).is_ok());
        assert!(super::check_toolpath_filters(&session, &[], Some(&id)).is_ok());
    }

    /// K6 (feeds contract P2, ruling Q6): `project --emit-gcode` and `run`
    /// take `export_gcode_checked`, then `report_export_checks`. The K6
    /// project exports, and `summary.json` names each finding with the
    /// header line of the program.
    #[test]
    #[expect(
        clippy::panic,
        reason = "test code: a panic is how a test reports a failure"
    )]
    fn the_summary_names_each_finding_k6() {
        use rs_cam_core::diagnostics::ids;
        let session = crate::k6_project::generated_and_simulated();
        let trace = session
            .simulation_result()
            .and_then(|s| s.cut_trace.clone());
        let exported = session.export_gcode_checked(trace.as_deref()).unwrap();
        let (gcode, summary) = report_export_checks(exported);
        assert!(summary.refused.is_none());
        for id in [
            ids::GEOM_CLEARANCE_Z_BELOW_RETRACT_Z,
            ids::SAFETY_CUTS_INTO_MODEL,
            // P22-0c-3 (one answer per move): with the fresh trace the
            // simulation's core answer supersedes the static
            // `safety.non_centre_cutting_plunge`.
            ids::SAFETY_NON_CENTRE_CUTTING_DESCENT,
            ids::EXPORT_OP_LEFT_OUT,
        ] {
            let line = summary
                .warnings
                .iter()
                .find(|line| line.contains(id))
                .unwrap_or_else(|| {
                    panic!("summary.json does not name {id}: {:?}", summary.warnings)
                });
            assert!(
                gcode.lines().any(|g| g.contains(line.as_str())),
                "the program header does not hold `{line}`"
            );
        }
    }

    /// P22-0c-5 (P22-0c-4 open Q3): the per-toolpath count of
    /// `summary.json` reads the session door. On the simulated K6 project
    /// every walked toolpath has a fresh stock answer; its summary count is
    /// that answer (plus the report's obstacle hits) and equals the core
    /// diagnostic's `collision_count`, which the project `diag` prints.
    #[test]
    fn the_summary_count_reads_the_session_door_q3() {
        use rs_cam_core::session::ProjectSession;
        use rs_cam_core::stock::collision::{CollisionKind, HolderCollisionCheck};
        let session = crate::k6_project::generated_and_simulated();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let sweep = session.holder_collision_sweep(&cancel);
        let counts = ProjectSession::holder_collision_counts_of(&sweep);
        let checks = session.holder_checks_with_stock(counts.clone());
        let diag = session.diagnostics_with_holder_collisions(counts);
        let mut stock_answers = 0;
        for (_, id, outcome) in &sweep {
            let report = outcome
                .as_ref()
                .ok()
                .and_then(|o| o.as_ref())
                .map(|o| &o.collision_report);
            let check = checks.iter().find(|(tp, _)| tp == id).map(|(_, c)| *c);
            let got = summary_holder_count(check, report, outcome.is_err());
            if let Some(HolderCollisionCheck::MeasuredOnStock(n)) = check {
                stock_answers += 1;
                let others = report.map_or(0, |r| {
                    r.collisions
                        .iter()
                        .filter(|c| c.kind != CollisionKind::Workpiece)
                        .count()
                });
                assert_eq!(got, Some(n + others), "toolpath {id}");
            }
            let core = diag
                .per_toolpath
                .iter()
                .find(|d| d.toolpath_id == *id)
                .and_then(|d| d.collision_count);
            assert_eq!(got, core, "toolpath {id}: the summary and the diag agree");
        }
        assert!(stock_answers > 0, "the fixture has a fresh stock answer");
    }
}
