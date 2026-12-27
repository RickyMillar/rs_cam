//! `rs_cam_cli variants`: one shared prefix, then N variants of the tail.
//!
//! A finishing experiment changes the last operations of one setup. The
//! operations before them (the PREFIX) are the same in every variant, and
//! they take most of the time. This command generates the prefix one time
//! in one session, then runs each variant on a CLONE of that session.
//!
//! The contract:
//!
//! - **Prefix once.** The base project loads one time. The plan walk
//!   ([`crate::project::run_generation_plan_under`]) generates the enabled
//!   operations of the named setup up to and including `--keep-through`.
//! - **Clone per variant.** `ProjectSession` is `Clone`; a variant never
//!   writes to the base session or to another variant.
//! - **Commands only.** The tail of the clone becomes the tail of the
//!   variant file through `ProjectSession::apply` ([`apply_tail`]). The
//!   command then saves the clone and the variant session and compares the
//!   two project files: a clone that is not the variant file is refused.
//! - **Parity with `project`.** The variant walk and the report are the
//!   functions `project` runs. The walk does not generate an operation that
//!   holds a result (`PlanWalkOptions::skip_current`).
//!
//! A variant file is the base file with another tail in the named setup,
//! and possibly other tools for that tail. Every other difference is
//! refused by name: the variant would otherwise run the base value.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Context, Result};
use serde::Serialize;
use tracing::{info, warn};

use rs_cam_core::ToolpathId;
use rs_cam_core::budget::BudgetGuard;
use rs_cam_core::dressup::feed_modulation::ModulationStrategy;
use rs_cam_core::ids::{ModelId, ToolId};
use rs_cam_core::session::generation_plan::Scope;
use rs_cam_core::session::{
    AddToolArgs, AddToolpathArgs, Command, FeedModulationSwitch, ProjectSession, RemoveToolArgs,
    RemoveToolpathArgs, ReorderToolpathArgs, ReplaceToolArgs, ReplaceToolpathConfigArgs,
};
use rs_cam_core::toolpath::{MoveIntent, MoveType};

use crate::command::apply_command;
use crate::project::{
    BlockedEntry, FeedModulationUsed, GenerationErrorEntry, PlanWalkOptions, ReportOptions,
    ReportRow, ResolutionUsed, prepare_project_session, report_session, run_generation_plan_under,
    skip_ids_with_setup_filter,
};

/// The arguments of one `variants` run.
pub(crate) struct VariantsArgs {
    pub base: PathBuf,
    /// The setup that runs: its name or its id (the rule of
    /// `project --setup`).
    pub setup: String,
    /// The last operation of the prefix.
    pub keep_through: ToolpathId,
    /// `(name, project file)` of each variant, in run order.
    pub variants: Vec<(String, PathBuf)>,
    pub output_dir: PathBuf,
    /// How many variants run at one time.
    pub jobs: usize,
    pub emit_gcode: bool,
    pub deviations: bool,
    pub summary: bool,
    pub resolution: Option<f64>,
    pub feed_modulation: Option<FeedModulationSwitch>,
    pub modulation_strategy: ModulationStrategy,
    pub modulation_feed_scale: f64,
}

/// One entry of `--variants-file`.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct VariantFileEntry {
    name: String,
    project: PathBuf,
}

/// Read `--variants-file`: a JSON list of `{"name": .., "project": ..}`.
/// A relative `project` path is relative to the working directory.
///
/// # Errors
/// When the file does not read or is not that JSON.
pub(crate) fn read_variants_file(path: &Path) -> Result<Vec<(String, PathBuf)>> {
    let text = std::fs::read_to_string(path).context(format!(
        "Failed to read the variants file {}",
        path.display()
    ))?;
    let entries: Vec<VariantFileEntry> = serde_json::from_str(&text).context(format!(
        "{} is not a JSON list of {{\"name\": .., \"project\": ..}}",
        path.display()
    ))?;
    Ok(entries.into_iter().map(|e| (e.name, e.project)).collect())
}

/// Parse one `--variant <name>=<project.toml>`.
///
/// # Errors
/// When the token has no `=`, or an empty side.
pub(crate) fn parse_variant_flag(token: &str) -> Result<(String, PathBuf), String> {
    match token.split_once('=') {
        Some((name, path)) if !name.trim().is_empty() && !path.trim().is_empty() => {
            Ok((name.trim().to_owned(), PathBuf::from(path.trim())))
        }
        Some(_) | None => Err(format!("'{token}' is not <name>=<project.toml>")),
    }
}

// ── The record of a run ─────────────────────────────────────────────────

/// How one variant ended.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case", tag = "status")]
enum VariantStatus {
    Ok,
    /// G-FAILEDOP: the variant ran to the report, and at least one enabled
    /// tail operation did not generate. The record lists each one under
    /// `generation_errors` or `awaiting_prior_stock`.
    Incomplete,
    /// The variant file is not the base with another tail, or a session
    /// command could not make the tail. Nothing ran.
    Refused {
        reason: String,
    },
    /// The variant started and a step failed.
    Failed {
        error: String,
    },
}

/// The wall seconds of one variant.
#[derive(Debug, Clone, Copy, Default, Serialize)]
struct VariantSeconds {
    /// Load the variant file, compare it with the base, clone the base
    /// session and apply the tail commands.
    apply: f64,
    /// The Generate steps of the walk.
    generate: f64,
    /// The simulations of the walk, the closing one included.
    simulate: f64,
    /// P2: the plan carves of the walk.
    carve: f64,
    /// The report (collision checks, files, G-code, run book) and the
    /// deviation grid.
    report: f64,
    total: f64,
}

/// One tail operation of a variant.
#[derive(Debug, Clone, Serialize)]
struct TailRow {
    #[serde(flatten)]
    row: ReportRow,
    /// The count of moves with the intent `Retract`.
    retract_moves: usize,
    /// The count of rapid moves that go up with no XY motion. A retract
    /// that a dressup wrote as a plain rapid counts here and not above.
    rapid_lifts: usize,
}

/// One variant in `variants.json`.
#[derive(Debug, Clone, Serialize)]
struct VariantRecord {
    name: String,
    project: String,
    #[serde(flatten)]
    status: VariantStatus,
    seconds: VariantSeconds,
    /// The count of operations the walk generated, and the count it did
    /// not generate because each held a result (the prefix).
    generated: usize,
    already_current: usize,
    simulations: usize,
    /// P2: the plan steps the walk carved.
    carves: usize,
    /// The S5 prefix memo of the walk: lookups and hits.
    sim_memo_lookups: u64,
    sim_memo_hits: u64,
    tail: Vec<TailRow>,
    /// G-FAILEDOP: the tail operations whose generation failed, each with
    /// the core error text (the rows of `summary.json`
    /// `generation_errors`). They have no `tail` row.
    generation_errors: Vec<GenerationErrorEntry>,
    /// The tail operations that did not generate because an upstream
    /// simulated stock was missing, each with its blocking id (the rows of
    /// `summary.json` `awaiting_prior_stock`). They have no `tail` row.
    awaiting_prior_stock: Vec<BlockedEntry>,
    output_dir: String,
}

/// `variants.json`.
#[derive(Serialize)]
struct VariantsFile {
    base: String,
    setup: String,
    keep_through: ToolpathId,
    prefix: Vec<ToolpathId>,
    base_tail: Vec<ToolpathId>,
    /// The wall seconds of the shared prefix: load, generate, simulate.
    prefix_seconds: PrefixSeconds,
    jobs: usize,
    variants: Vec<VariantRecord>,
}

#[derive(Debug, Clone, Copy, Serialize)]
struct PrefixSeconds {
    load: f64,
    generate: f64,
    simulate: f64,
    /// P2: the plan carves of the prefix walk.
    carve: f64,
    total: f64,
}

// ── The saved form of a session ─────────────────────────────────────────

/// The project file that `session` saves, as a TOML value with the tools
/// keyed by id. This is the one compare form of the command: both sessions
/// save into the same folder, so a model path has one spelling.
fn saved_form(session: &ProjectSession, path: &Path) -> Result<toml::Value> {
    session
        .save(path)
        .map_err(|e| anyhow::anyhow!("save the compare form {}: {e}", path.display()))?;
    let text =
        std::fs::read_to_string(path).context(format!("Failed to read {}", path.display()))?;
    let mut form: toml::Value =
        toml::from_str(&text).context(format!("{} is not TOML", path.display()))?;
    // The tools list has no order that a command can set, so the form
    // holds the tools in a table by id.
    if let Some(table) = form.as_table_mut()
        && let Some(toml::Value::Array(tools)) = table.remove("tools")
    {
        let mut by_id = toml::map::Map::new();
        for tool in tools {
            let key = tool
                .get("id")
                .map_or_else(|| "?".to_owned(), ToString::to_string);
            let _ = by_id.insert(key, tool);
        }
        let _ = table.insert("tools".to_owned(), toml::Value::Table(by_id));
    }
    Ok(form)
}

/// The path of the first value that differs between `a` and `b`, or `None`
/// when the two are equal.
fn first_difference(a: &toml::Value, b: &toml::Value, path: &str) -> Option<String> {
    let join = |key: &str| {
        if path.is_empty() {
            key.to_owned()
        } else {
            format!("{path}.{key}")
        }
    };
    match (a, b) {
        (toml::Value::Table(ta), toml::Value::Table(tb)) => {
            let keys: BTreeSet<&String> = ta.keys().chain(tb.keys()).collect();
            keys.into_iter()
                .find_map(|key| match (ta.get(key), tb.get(key)) {
                    (Some(va), Some(vb)) => first_difference(va, vb, &join(key)),
                    (Some(_), None) | (None, Some(_)) => Some(join(key)),
                    (None, None) => None,
                })
        }
        (toml::Value::Array(aa), toml::Value::Array(ab)) => {
            if aa.len() != ab.len() {
                return Some(format!("{path} (length {} against {})", aa.len(), ab.len()));
            }
            aa.iter()
                .zip(ab.iter())
                .enumerate()
                .find_map(|(i, (va, vb))| first_difference(va, vb, &format!("{path}[{i}]")))
        }
        _ => (a != b).then(|| path.to_owned()),
    }
}

/// The toolpath entries of setup `setup_index` in a saved form.
fn setup_toolpaths(form: &toml::Value, setup_index: usize) -> &[toml::Value] {
    form.get("setups")
        .and_then(|s| s.get(setup_index))
        .and_then(|s| s.get("toolpaths"))
        .and_then(toml::Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// `#<id> '<name>'` of one toolpath entry of a saved form.
fn entry_label(entry: &toml::Value) -> String {
    let id = entry
        .get("id")
        .map_or_else(|| "?".to_owned(), ToString::to_string);
    let name = entry
        .get("name")
        .and_then(toml::Value::as_str)
        .unwrap_or("");
    format!("#{id} '{name}'")
}

/// Why the variant form is not "the base with another tail", or `None`.
///
/// The order of the checks: the prefix operations (the reason names the
/// first one that differs), the tool of each operation outside the tail,
/// then every other section.
fn difference_outside_tail(
    base: &toml::Value,
    variant: &toml::Value,
    setup_index: usize,
    prefix_len: usize,
) -> Option<String> {
    let base_ops = setup_toolpaths(base, setup_index);
    let variant_ops = setup_toolpaths(variant, setup_index);
    for (position, base_op) in base_ops.iter().take(prefix_len).enumerate() {
        let Some(variant_op) = variant_ops.get(position) else {
            return Some(format!(
                "the prefix operation {} is missing: the variant setup holds {} operations",
                entry_label(base_op),
                variant_ops.len()
            ));
        };
        if base_op.get("id") != variant_op.get("id") {
            return Some(format!(
                "the prefix differs at position {position}: the base holds the operation {}, the variant holds {}",
                entry_label(base_op),
                entry_label(variant_op)
            ));
        }
        if let Some(at) = first_difference(base_op, variant_op, "") {
            return Some(format!(
                "the prefix operation {} differs from the base at '{at}'",
                entry_label(base_op)
            ));
        }
    }

    // The tool of each operation that the variant does not replace.
    let setups = |form: &toml::Value| -> Vec<toml::Value> {
        form.get("setups")
            .and_then(toml::Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let base_setups = setups(base);
    let variant_setups = setups(variant);
    for (index, setup) in base_setups.iter().enumerate() {
        let ops = setup
            .get("toolpaths")
            .and_then(toml::Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let kept = if index == setup_index {
            ops.get(..prefix_len).unwrap_or(ops)
        } else {
            ops
        };
        for op in kept {
            let Some(tool_id) = op.get("tool_id") else {
                continue;
            };
            let key = tool_id.to_string();
            let tool_of = |form: &toml::Value| form.get("tools").and_then(|t| t.get(&key)).cloned();
            match (tool_of(base), tool_of(variant)) {
                (Some(a), Some(b)) => {
                    if let Some(at) = first_difference(&a, &b, "") {
                        return Some(format!(
                            "the tool #{key} of the operation {} differs from the base at '{at}'",
                            entry_label(op)
                        ));
                    }
                }
                (Some(_), None) => {
                    return Some(format!(
                        "the variant holds no tool #{key}, the tool of the operation {}",
                        entry_label(op)
                    ));
                }
                (None, _) => {}
            }
        }
    }

    // Every other section: the top-level tables, each other setup, and the
    // keys of the named setup that are not its toolpath list.
    let empty = toml::map::Map::new();
    let base_top = base.as_table().unwrap_or(&empty);
    let variant_top = variant.as_table().unwrap_or(&empty);
    let keys: BTreeSet<&String> = base_top.keys().chain(variant_top.keys()).collect();
    for key in keys {
        if key == "tools" || key == "setups" {
            continue;
        }
        let differs = match (base_top.get(key), variant_top.get(key)) {
            (Some(a), Some(b)) => first_difference(a, b, key),
            (Some(_), None) | (None, Some(_)) => Some(key.clone()),
            (None, None) => None,
        };
        if let Some(at) = differs {
            return Some(format!(
                "'{at}' differs from the base, and it is not in the tail"
            ));
        }
    }
    if base_setups.len() != variant_setups.len() {
        return Some(format!(
            "the variant holds {} setups, the base holds {}",
            variant_setups.len(),
            base_setups.len()
        ));
    }
    for (index, (a, b)) in base_setups.iter().zip(variant_setups.iter()).enumerate() {
        let name = a.get("name").and_then(toml::Value::as_str).unwrap_or("");
        if index != setup_index {
            if let Some(at) = first_difference(a, b, "") {
                return Some(format!(
                    "the setup '{name}' differs from the base at '{at}', and only the named setup has a tail"
                ));
            }
            continue;
        }
        let without_ops = |setup: &toml::Value| {
            let mut setup = setup.clone();
            if let Some(table) = setup.as_table_mut() {
                let _ = table.remove("toolpaths");
            }
            setup
        };
        if let Some(at) = first_difference(&without_ops(a), &without_ops(b), "") {
            return Some(format!(
                "the setup '{name}' differs from the base at '{at}', outside its toolpath list"
            ));
        }
    }
    None
}

// ── The tail commands ───────────────────────────────────────────────────

/// A variant the command does not run, with the reason.
struct Refusal(String);

fn refuse<E: std::fmt::Display>(what: &str) -> impl Fn(E) -> Refusal + '_ {
    move |error| Refusal(format!("{what}: {error}"))
}

/// The ids of the operations of setup `setup_index`, in the setup's own
/// toolpath order.
fn setup_ids(session: &ProjectSession, setup_index: usize) -> Vec<ToolpathId> {
    session
        .list_setups()
        .get(setup_index)
        .map(|setup| {
            setup
                .toolpath_indices()
                .iter()
                .filter_map(|&index| session.toolpath_config_at(index))
                .map(|tc| tc.id)
                .collect()
        })
        .unwrap_or_default()
}

fn index_of(session: &ProjectSession, id: ToolpathId) -> Result<usize, Refusal> {
    session
        .find_toolpath_config_by_id(id)
        .map(|(index, _)| index)
        .ok_or_else(|| Refusal(format!("the session holds no operation #{}", id.raw())))
}

/// Make the tail of `clone` equal to the tail of `variant` in setup
/// `setup_index`, through session commands only.
///
/// How each id stays the id of the variant file:
///
/// - An operation whose id the base tail also holds is replaced in place
///   (`ReplaceToolpathConfig`). The slot keeps its id.
/// - A tool whose id the base also holds is replaced in place
///   (`ReplaceTool`).
/// - A NEW operation or tool goes through `AddToolpath` or `AddTool`. The
///   session gives it its next free id. The variant is refused when that id
///   is not the id of the file; the reason names the id to write.
/// - `ReorderToolpath` then gives the tail the order of the file.
///
/// `ReplaceToolpathConfig` seeds the suggested fields when the tool of the
/// operation changes, and `AddToolpath` can write a floor (UX-7b). A second
/// `ReplaceToolpathConfig` with the same tool writes the configuration of
/// the file over both; the caller then compares the saved forms.
fn apply_tail(
    clone: &mut ProjectSession,
    variant: &ProjectSession,
    base_form: &toml::Value,
    variant_form: &toml::Value,
    setup_index: usize,
    prefix_len: usize,
) -> Result<(), Refusal> {
    // 1. Tools: replace the ones that differ, add the new ones.
    for tool in variant.tools() {
        match clone.tool_by_id(tool.id) {
            Some(held) if held == tool => {}
            Some(_) => {
                let _ = apply_command(
                    clone,
                    Command::ReplaceTool(ReplaceToolArgs {
                        tool_id: tool.id,
                        config: Box::new(tool.clone()),
                    }),
                )
                .map_err(refuse(&format!("replace the tool #{}", tool.id.raw())))?;
            }
            None => {
                let effects = apply_command(
                    clone,
                    Command::AddTool(AddToolArgs {
                        tool: Box::new(tool.clone()),
                    }),
                )
                .map_err(refuse(&format!("add the tool #{}", tool.id.raw())))?;
                let given: Option<ToolId> = effects
                    .created
                    .and_then(|index| clone.tools().get(index))
                    .map(|t| t.id);
                if given != Some(tool.id) {
                    return Err(Refusal(format!(
                        "the tool #{} '{}' is new, and `AddTool` gives a new tool the id {}. No command sets a tool id. Write that id in the variant file",
                        tool.id.raw(),
                        tool.name,
                        given.map_or_else(|| "?".to_owned(), |id| id.raw().to_string()),
                    )));
                }
            }
        }
    }

    // 2. Remove the base tail operations that the variant does not hold.
    let variant_tail: Vec<ToolpathId> = setup_ids(variant, setup_index)
        .into_iter()
        .skip(prefix_len)
        .collect();
    let base_tail: Vec<ToolpathId> = setup_ids(clone, setup_index)
        .into_iter()
        .skip(prefix_len)
        .collect();
    for id in base_tail.iter().rev() {
        if variant_tail.contains(id) {
            continue;
        }
        let index = index_of(clone, *id)?;
        let _ = apply_command(clone, Command::RemoveToolpath(RemoveToolpathArgs { index }))
            .map_err(refuse(&format!("remove the operation #{}", id.raw())))?;
    }

    // 3. Replace or add each operation of the variant tail.
    let entry_of = |form: &toml::Value, id: ToolpathId| -> Option<toml::Value> {
        setup_toolpaths(form, setup_index)
            .iter()
            .find(|entry| {
                entry
                    .get("id")
                    .and_then(toml::Value::as_integer)
                    .is_some_and(|raw| usize::try_from(raw).is_ok_and(|raw| raw == id.raw()))
            })
            .cloned()
    };
    for id in &variant_tail {
        let Some((_, config)) = variant.find_toolpath_config_by_id(*id) else {
            return Err(Refusal(format!(
                "the variant session holds no operation #{}",
                id.raw()
            )));
        };
        let replace = |clone: &mut ProjectSession| -> Result<(), Refusal> {
            let index = index_of(clone, *id)?;
            let _ = apply_command(
                clone,
                Command::ReplaceToolpathConfig(ReplaceToolpathConfigArgs {
                    index,
                    config: Box::new(config.clone()),
                }),
            )
            .map_err(refuse(&format!("replace the operation #{}", id.raw())))?;
            Ok(())
        };
        if base_tail.contains(id) {
            if entry_of(base_form, *id) == entry_of(variant_form, *id) {
                continue;
            }
            let tool_moves = clone
                .find_toolpath_config_by_id(*id)
                .is_some_and(|(_, held)| held.tool_id != config.tool_id);
            replace(clone)?;
            if tool_moves {
                replace(clone)?;
            }
            continue;
        }
        if clone.find_toolpath_config_by_id(*id).is_some() {
            return Err(Refusal(format!(
                "the operation #{} of the variant tail has the id of a base operation outside the tail",
                id.raw()
            )));
        }
        let effects = apply_command(
            clone,
            Command::AddToolpath(AddToolpathArgs {
                setup_index,
                config: Box::new(config.clone()),
            }),
        )
        .map_err(refuse(&format!("add the operation #{}", id.raw())))?;
        let given = effects
            .created
            .and_then(|index| clone.toolpath_config_at(index))
            .map(|tc| tc.id);
        if given != Some(*id) {
            return Err(Refusal(format!(
                "the operation #{} '{}' is new, and `AddToolpath` gives a new operation the id {}. No command sets the id of a new operation. Write that id in the variant file (an operation that keeps a base tail id is replaced in place)",
                id.raw(),
                config.name,
                given.map_or_else(|| "?".to_owned(), |id| id.raw().to_string()),
            )));
        }
        replace(clone)?;
    }

    // 4. The order of the file.
    for (position, want) in variant_tail.iter().enumerate() {
        let now: Vec<ToolpathId> = setup_ids(clone, setup_index)
            .into_iter()
            .skip(prefix_len)
            .collect();
        let Some(held) = now.get(position).copied() else {
            return Err(Refusal(format!(
                "the tail holds {} operations after the commands, the variant holds {}",
                now.len(),
                variant_tail.len()
            )));
        };
        if held == *want {
            continue;
        }
        let from_index = index_of(clone, *want)?;
        let to_index = index_of(clone, held)?;
        let _ = apply_command(
            clone,
            Command::ReorderToolpath(ReorderToolpathArgs {
                from_index,
                to_index,
            }),
        )
        .map_err(refuse(&format!("move the operation #{}", want.raw())))?;
    }

    // 5. Remove the base tools that the variant does not hold.
    let unused: Vec<ToolId> = clone
        .tools()
        .iter()
        .map(|t| t.id)
        .filter(|id| variant.tool_by_id(*id).is_none())
        .collect();
    for id in unused {
        let Some(index) = clone.tools().iter().position(|t| t.id == id) else {
            continue;
        };
        let _ = apply_command(clone, Command::RemoveTool(RemoveToolArgs { index }))
            .map_err(refuse(&format!("remove the tool #{}", id.raw())))?;
    }
    Ok(())
}

// ── The deviation grid ──────────────────────────────────────────────────

/// `deviations.json` when the command writes no grid.
#[derive(Serialize)]
struct NoDeviations {
    written: bool,
    reason: String,
}

/// `deviations.json`.
#[derive(Serialize)]
struct DeviationsFile {
    written: bool,
    /// `deviations.bin`: two dense grids of little-endian `f32`, row-major
    /// (`index = row * cols + col`): first `dev`, then `top_z`. A cell with
    /// no sample holds NaN in both.
    file: &'static str,
    layout: &'static str,
    rows: usize,
    cols: usize,
    /// The cell size of the dexel grid of the setup, in mm.
    cell_mm: f64,
    /// The x and y of the centre of cell (row 0, col 0), in the frame of
    /// the samples (`frame`).
    origin_xy: Option<[f64; 2]>,
    /// The x and y change for one column, and for one row. A least-squares
    /// fit of the sample positions over (row, col); `max_fit_residual_mm`
    /// is the largest distance of a sample from the fit.
    col_step_xy: Option<[f64; 2]>,
    row_step_xy: Option<[f64; 2]>,
    max_fit_residual_mm: Option<f64>,
    frame: &'static str,
    /// The ordinal of the simulation group of the setup
    /// (`ColumnDeviation::group`), and how the command found it.
    group_ordinal: usize,
    group_found_by: &'static str,
    /// The count of samples of the group: the cells that are not NaN.
    sample_count: usize,
    /// `dev` = column top z minus model z, in mm.
    dev: &'static str,
    /// `top_z` = the top of the column in the local frame of the setup.
    top_z: &'static str,
    /// The model the deviations refer to.
    reference_model: serde_json::Value,
    /// The cell size of the whole-stock column grid as the result states
    /// it (`SimulationResult::column_grid_cell_mm`).
    column_grid_cell_mm: f64,
}

/// A least-squares fit of `value = v0 + a * col + b * row`: `(v0, a, b)`.
fn fit_plane(samples: &[(f64, f64, f64)]) -> Option<(f64, f64, f64)> {
    // Normal equations of the three unknowns, solved by Cramer's rule.
    let n = samples.len() as f64;
    let (mut sc, mut sr, mut scc, mut srr, mut scr, mut sv, mut scv, mut srv) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &(col, row, value) in samples {
        sc += col;
        sr += row;
        scc += col * col;
        srr += row * row;
        scr += col * row;
        sv += value;
        scv += col * value;
        srv += row * value;
    }
    let det3 = |m: [[f64; 3]; 3]| {
        let [[a, b, c], [d, e, f], [g, h, i]] = m;
        a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    };
    let det = det3([[n, sc, sr], [sc, scc, scr], [sr, scr, srr]]);
    if det.abs() < 1e-9 {
        return None;
    }
    let v0 = det3([[sv, sc, sr], [scv, scc, scr], [srv, scr, srr]]) / det;
    let a = det3([[n, sv, sr], [sc, scv, scr], [sr, srv, srr]]) / det;
    let b = det3([[n, sc, sv], [sc, scc, scv], [sr, scr, srv]]) / det;
    Some((v0, a, b))
}

/// Write `deviations.bin` and `deviations.json` from the setup's final
/// checkpoint in the closing simulation of `session`.
///
/// The reference is the one mesh model among the models (`model_id`) that
/// the simulated toolpaths of the setup name; a 2D model does not count.
/// The JSON says `written: false` with a reason when those models hold no
/// mesh or more than one mesh. The command never falls back to another
/// model of the project.
fn write_deviations(session: &ProjectSession, setup_index: usize, dir: &Path) -> Result<()> {
    let json_path = dir.join("deviations.json");
    let none = |reason: String| -> Result<()> {
        warn!("deviations not written: {reason}");
        let text = serde_json::to_string_pretty(&NoDeviations {
            written: false,
            reason,
        })?;
        std::fs::write(&json_path, text).context(format!("Failed to write {}", json_path.display()))
    };
    let Some(sim) = session.simulation_result() else {
        return none("the session holds no simulation".to_owned());
    };
    // The last simulated boundary of the setup identifies its checkpoint.
    let ids = setup_ids(session, setup_index);
    let Some(boundary_index) = sim
        .boundaries
        .iter()
        .rposition(|boundary| ids.contains(&boundary.id))
    else {
        return none("no simulated operation of the setup".to_owned());
    };
    let Some(checkpoint) = sim
        .checkpoints
        .iter()
        .find(|checkpoint| checkpoint.boundary_index == boundary_index)
    else {
        return none("the setup's final simulated boundary has no checkpoint".to_owned());
    };

    // The models that the simulated toolpaths of the setup name. A 2D model
    // cannot be a deviation reference, so only the mesh models count.
    let named: BTreeSet<_> = sim
        .boundaries
        .iter()
        .filter(|boundary| ids.contains(&boundary.id))
        .filter_map(|boundary| {
            session
                .find_toolpath_config_by_id(boundary.id)
                .map(|(_, config)| config.model_id)
        })
        .collect();
    let describe = |id: ModelId| -> String {
        match session.models().iter().find(|model| model.id == id) {
            Some(model) => format!("{} ({})", id.raw(), model.name),
            None => format!("{} (not in the project)", id.raw()),
        }
    };
    let meshes: Vec<_> = session
        .models()
        .iter()
        .filter(|model| named.contains(&model.id))
        .filter_map(|model| model.mesh.as_deref().map(|mesh| (model, mesh)))
        .collect();
    let (reference, mesh) = match meshes.as_slice() {
        [one] => *one,
        [] => {
            if named.is_empty() {
                return none("no simulated toolpath of the setup names a model".to_owned());
            }
            let names: Vec<_> = named.iter().map(|id| describe(*id)).collect();
            return none(format!(
                "the simulated toolpaths of the setup name the models {}, and none of them holds \
                 a mesh",
                names.join(", ")
            ));
        }
        _ => {
            let names: Vec<_> = meshes.iter().map(|(model, _)| describe(model.id)).collect();
            return none(format!(
                "the simulated toolpaths of the setup name more than one mesh model ({}), so the \
                 reference model is ambiguous",
                names.join(", ")
            ));
        }
    };
    // Kept grids (stage 2): the checkpoint of the last boundary of a setup
    // is its group tail, and a batch run keeps every group tail.
    let (samples, stock) = match (
        rs_cam_core::compute::simulate::collect_checkpoint_column_deviations(checkpoint, mesh),
        checkpoint.held_stock(),
    ) {
        (Ok(samples), Ok(stock)) => (samples, stock),
        (Err(dropped), _) | (_, Err(dropped)) => return none(dropped.to_string()),
    };
    if samples.is_empty() {
        return none("the checkpoint has no column-deviation samples".to_owned());
    }
    let grid = &stock.z_grid;
    let group = checkpoint.group_ordinal;

    let cells = grid.rows * grid.cols;
    let mut dev = vec![f32::NAN; cells];
    let mut top = vec![f32::NAN; cells];
    let mut fit_x: Vec<(f64, f64, f64)> = Vec::new();
    let mut fit_y: Vec<(f64, f64, f64)> = Vec::new();
    let mut sample_count = 0usize;
    for sample in &samples {
        let cell = sample.row * grid.cols + sample.col;
        if let (Some(d), Some(t)) = (dev.get_mut(cell), top.get_mut(cell)) {
            *d = sample.dev;
            *t = sample.top_z;
            sample_count += 1;
            fit_x.push((sample.col as f64, sample.row as f64, sample.x));
            fit_y.push((sample.col as f64, sample.row as f64, sample.y));
        }
    }
    let fit = fit_plane(&fit_x).zip(fit_plane(&fit_y));
    let residual = fit.map(|((x0, xc, xr), (y0, yc, yr))| {
        fit_x
            .iter()
            .zip(fit_y.iter())
            .map(|(&(col, row, x), &(_, _, y))| {
                (x - (x0 + xc * col + xr * row)).hypot(y - (y0 + yc * col + yr * row))
            })
            .fold(0.0_f64, f64::max)
    });

    let mut bytes: Vec<u8> = Vec::with_capacity(cells * 8);
    for value in dev.iter().chain(top.iter()) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let bin_path = dir.join("deviations.bin");
    std::fs::write(&bin_path, bytes).context(format!("Failed to write {}", bin_path.display()))?;

    let file = DeviationsFile {
        written: true,
        file: "deviations.bin",
        layout: "f32 little-endian, row-major (index = row * cols + col): the dev grid (rows * cols values), then the top_z grid (rows * cols values); NaN = no sample",
        rows: grid.rows,
        cols: grid.cols,
        cell_mm: grid.cell_size,
        origin_xy: fit.map(|((x0, _, _), (y0, _, _))| [x0, y0]),
        col_step_xy: fit.map(|((_, xc, _), (_, yc, _))| [xc, yc]),
        row_step_xy: fit.map(|((_, _, xr), (_, _, yr))| [xr, yr]),
        max_fit_residual_mm: residual,
        frame: "x and y are ColumnDeviation::x and ::y: the world frame for a setup with face up = top and no rotation, else the stock-relative global frame (the stock origin is not added)",
        group_ordinal: group,
        group_found_by: "the group ordinal stored by the setup's exact final simulation checkpoint",
        sample_count,
        dev: "column top z minus model z, mm, against the nearer of the model top and bottom surface; a column far from both has no sample",
        top_z: "the column top in the local stock frame of the setup, mm",
        reference_model: serde_json::json!({
            "id": reference.id.raw(),
            "name": reference.name,
            "path": reference.path.display().to_string(),
            "rule": "the one mesh model among the models (model_id) of the simulated toolpaths of the setup; a 2D model does not count",
        }),
        column_grid_cell_mm: sim.column_grid_cell_mm,
    };
    std::fs::write(&json_path, serde_json::to_string_pretty(&file)?)
        .context(format!("Failed to write {}", json_path.display()))?;
    info!(
        path = %bin_path.display(),
        rows = grid.rows,
        cols = grid.cols,
        samples = sample_count,
        group,
        "Wrote deviations"
    );
    Ok(())
}

// ── One variant ─────────────────────────────────────────────────────────

/// What every variant reads from the prefix run.
struct Shared<'a> {
    args: &'a VariantsArgs,
    base: &'a ProjectSession,
    base_form: &'a toml::Value,
    scratch: &'a Path,
    setup_index: usize,
    prefix: &'a [ToolpathId],
    /// The toolpaths of every other setup: the walk does not generate
    /// them, and the simulation does not carve them.
    other_setups: &'a [ToolpathId],
    settled: &'a (ResolutionUsed, FeedModulationUsed),
    guard: &'a BudgetGuard,
}

/// The counts of retract moves of one toolpath result.
fn retract_counts(session: &ProjectSession, id: ToolpathId) -> (usize, usize) {
    let Some(result) = session
        .find_toolpath_config_by_id(id)
        .and_then(|(index, _)| session.result_at(index))
    else {
        return (0, 0);
    };
    let moves = &result.annotated().toolpath.moves;
    let retracts = moves
        .iter()
        .filter(|m| m.intent == MoveIntent::Retract)
        .count();
    let lifts = moves
        .windows(2)
        .filter(|pair| match pair {
            [from, to] => {
                to.move_type == MoveType::Rapid
                    && to.target.z > from.target.z + 1e-6
                    && (to.target.x - from.target.x).abs() < 1e-6
                    && (to.target.y - from.target.y).abs() < 1e-6
            }
            _ => false,
        })
        .count();
    (retracts, lifts)
}

/// Run one variant: compare, clone, apply the tail, walk, report.
fn run_variant(shared: &Shared<'_>, name: &str, project: &Path) -> VariantRecord {
    let started = Instant::now();
    let out_dir = shared.args.output_dir.join(name);
    let mut record = VariantRecord {
        name: name.to_owned(),
        project: project.display().to_string(),
        status: VariantStatus::Ok,
        seconds: VariantSeconds::default(),
        generated: 0,
        already_current: 0,
        simulations: 0,
        carves: 0,
        sim_memo_lookups: 0,
        sim_memo_hits: 0,
        tail: Vec::new(),
        generation_errors: Vec::new(),
        awaiting_prior_stock: Vec::new(),
        output_dir: out_dir.display().to_string(),
    };
    let outcome = variant_steps(shared, name, project, &out_dir, &mut record);
    record.seconds.total = started.elapsed().as_secs_f64();
    match outcome {
        Ok(Ok(())) => info!(seconds = record.seconds.total, "variant finished"),
        Ok(Err(Refusal(reason))) => {
            warn!("variant refused: {reason}");
            record.status = VariantStatus::Refused { reason };
        }
        Err(error) => {
            let error = format!("{error:#}");
            warn!("variant failed: {error}");
            record.status = VariantStatus::Failed { error };
        }
    }
    record
}

/// The steps of [`run_variant`]. The outer error is a failure, the inner
/// one a refusal.
fn variant_steps(
    shared: &Shared<'_>,
    name: &str,
    project: &Path,
    out_dir: &Path,
    record: &mut VariantRecord,
) -> Result<Result<(), Refusal>> {
    let args = shared.args;
    let apply_started = Instant::now();
    let prefix_len = shared.prefix.len();

    // 1. The variant file, and what it changes.
    let path = project
        .canonicalize()
        .context(format!("Project file not found: {}", project.display()))?;
    let variant = ProjectSession::load(&path).context("Failed to load the variant project")?;
    let variant_form = saved_form(
        &variant,
        &shared.scratch.join(format!("{name}.variant.toml")),
    )?;
    if let Some(reason) = difference_outside_tail(
        shared.base_form,
        &variant_form,
        shared.setup_index,
        prefix_len,
    ) {
        return Ok(Err(Refusal(reason)));
    }

    // 2. The clone, and the tail of the variant through session commands.
    let mut session = shared.base.clone();
    if let Err(refusal) = apply_tail(
        &mut session,
        &variant,
        shared.base_form,
        &variant_form,
        shared.setup_index,
        prefix_len,
    ) {
        return Ok(Err(refusal));
    }
    // The clone must now BE the variant file. This holds the ids, the
    // planner origin and the boundary recipe of each tail operation, and
    // every value a command wrote beside the configuration it was given.
    let applied_form = saved_form(
        &session,
        &shared.scratch.join(format!("{name}.applied.toml")),
    )?;
    if let Some(at) = first_difference(&variant_form, &applied_form, "") {
        return Ok(Err(Refusal(format!(
            "after the tail commands the session is not the variant file: it differs at '{at}'"
        ))));
    }
    // The prefix must still hold its results, at the cell of the prefix
    // run. A finer tail tool can move an automatic cell.
    for id in shared.prefix {
        let held = session
            .find_toolpath_config_by_id(*id)
            .is_some_and(|(index, tc)| !tc.enabled || session.result_at(index).is_some());
        if !held {
            return Ok(Err(Refusal(format!(
                "the tail commands dropped the result of the prefix operation #{}, so the tail is an input of the prefix",
                id.raw()
            ))));
        }
    }
    let cell = session.simulation_resolution_mm();
    if cell.to_bits() != shared.settled.0.mm.to_bits() {
        return Ok(Err(Refusal(format!(
            "the variant tail moves the automatic simulation cell from {} mm to {cell} mm, so the prefix does not hold. State the cell with --resolution",
            shared.settled.0.mm
        ))));
    }
    record.seconds.apply = apply_started.elapsed().as_secs_f64();

    // 3. Make the clone current. The prefix holds its results, so the walk
    // generates the tail only; then the closing simulation.
    let walk = run_generation_plan_under(
        &mut session,
        &PlanWalkOptions {
            scope: Scope::Project,
            resolution: args.resolution,
            skip_ids: shared.other_setups.to_vec(),
            feed_modulation: args.feed_modulation,
            modulation_strategy: args.modulation_strategy,
            modulation_feed_scale: args.modulation_feed_scale,
            closing_simulation: true,
            skip_current: true,
            settled: Some(shared.settled.clone()),
        },
        shared.guard,
    )?;
    record.seconds.generate = walk.generate_s;
    record.seconds.simulate = walk.simulate_s;
    record.seconds.carve = walk.carve_s;
    record.generated = walk.generated;
    record.already_current = walk.already_current;
    record.simulations = walk.simulations;
    record.carves = walk.carves;
    record.sim_memo_lookups = walk.sim_memo.lookups;
    record.sim_memo_hits = walk.sim_memo.hits;
    // G-FAILEDOP: the tail operations that did not generate. The walk
    // generates no operation outside the tail, so the filter keeps all.
    let tail_ids: Vec<ToolpathId> = setup_ids(&session, shared.setup_index)
        .into_iter()
        .skip(prefix_len)
        .collect();
    record.generation_errors = walk
        .failed
        .iter()
        .filter(|entry| tail_ids.contains(&entry.toolpath_id))
        .cloned()
        .collect();
    record.awaiting_prior_stock = walk
        .blocked
        .iter()
        .filter(|entry| tail_ids.contains(&entry.toolpath_id))
        .cloned()
        .collect();
    if !record.generation_errors.is_empty() || !record.awaiting_prior_stock.is_empty() {
        record.status = VariantStatus::Incomplete;
    }

    // 4. The report of `project`, in the folder of the variant.
    let report_started = Instant::now();
    std::fs::create_dir_all(out_dir).context(format!(
        "Failed to create output dir: {}",
        out_dir.display()
    ))?;
    let gcode_path = out_dir.join(format!("{name}.nc"));
    let rows = report_session(
        &mut session,
        walk,
        &ReportOptions {
            output_dir: out_dir,
            summary: args.summary,
            emit_gcode: args.emit_gcode.then_some(gcode_path.as_path()),
            modulation_strategy: args.modulation_strategy,
            modulation_feed_scale: args.modulation_feed_scale,
            kinematics_injected: false,
            sim_artifact: false,
        },
    )?;
    if args.deviations {
        write_deviations(&session, shared.setup_index, out_dir)?;
    }
    record.tail = rows
        .into_iter()
        .filter(|row| tail_ids.contains(&row.id))
        .map(|row| {
            let (retract_moves, rapid_lifts) = retract_counts(&session, row.id);
            TailRow {
                row,
                retract_moves,
                rapid_lifts,
            }
        })
        .collect();
    record.seconds.report = report_started.elapsed().as_secs_f64();
    Ok(Ok(()))
}

// ── The command ─────────────────────────────────────────────────────────

/// A variant name is a folder name under the output directory.
fn check_variant_names(variants: &[(String, PathBuf)]) -> Result<()> {
    anyhow::ensure!(
        !variants.is_empty(),
        "no variant: pass --variant <name>=<project.toml> or --variants-file <json>"
    );
    let mut seen = BTreeSet::new();
    for (name, _) in variants {
        anyhow::ensure!(
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
                && !name.starts_with('.'),
            "the variant name '{name}' is not a folder name: use letters, digits, '-', '_' and '.'"
        );
        anyhow::ensure!(seen.insert(name), "the variant name '{name}' appears twice");
    }
    Ok(())
}

/// Print the table of `variants.json` on stderr.
fn print_table(file: &VariantsFile) {
    eprintln!(
        "\n=== Variants of '{}' after #{} ===",
        file.setup,
        file.keep_through.raw()
    );
    eprintln!(
        "Prefix {:?}: {:.1} s (load {:.1}, generate {:.1}, simulate {:.1})",
        file.prefix.iter().map(|id| id.raw()).collect::<Vec<_>>(),
        file.prefix_seconds.total,
        file.prefix_seconds.load,
        file.prefix_seconds.generate,
        file.prefix_seconds.simulate,
    );
    for variant in &file.variants {
        let status = match &variant.status {
            VariantStatus::Ok => "ok".to_owned(),
            VariantStatus::Incomplete => format!(
                "INCOMPLETE: {} tail operations failed, {} wait on prior stock",
                variant.generation_errors.len(),
                variant.awaiting_prior_stock.len()
            ),
            VariantStatus::Refused { reason } => format!("REFUSED: {reason}"),
            VariantStatus::Failed { error } => format!("FAILED: {error}"),
        };
        eprintln!(
            "{}: {status}  [{:.1} s: apply {:.1}, generate {:.1}, simulate {:.1}, report {:.1}]",
            variant.name,
            variant.seconds.total,
            variant.seconds.apply,
            variant.seconds.generate,
            variant.seconds.simulate,
            variant.seconds.report,
        );
        for tail in &variant.tail {
            let runtime = tail
                .row
                .runtime_s
                .map_or_else(|| "NOT MEASURED".to_owned(), |s| format!("{s:.0} s"));
            eprintln!(
                "  #{} {} ({}, {}): {} moves, cut {:.0} mm, rapid {:.0} mm, {runtime}, {} retract moves, {} rapid lifts",
                tail.row.id.raw(),
                tail.row.name,
                tail.row.operation,
                tail.row.tool,
                tail.row.move_count,
                tail.row.cutting_distance_mm,
                tail.row.rapid_distance_mm,
                tail.retract_moves,
                tail.rapid_lifts,
            );
        }
        for failed in &variant.generation_errors {
            eprintln!(
                "  #{} {}: generation FAILED: {}",
                failed.toolpath_id.raw(),
                failed.name,
                failed.error
            );
        }
        for waiting in &variant.awaiting_prior_stock {
            eprintln!(
                "  #{} {}: NOT GENERATED, waits on #{}",
                waiting.toolpath_id.raw(),
                waiting.name,
                waiting
                    .block
                    .blocking_toolpath_id
                    .map_or_else(|| "?".to_owned(), |id| id.raw().to_string())
            );
        }
    }
}

/// Run `rs_cam_cli variants`.
///
/// # Errors
/// - when the base project, the setup or `--keep-through` is not usable;
/// - when the prefix walk fails or leaves a prefix operation with no
///   result;
/// - an I/O error of `variants.json`.
///
/// A variant that is refused or fails does not stop the others; the
/// command then ends with an error after it writes `variants.json`.
pub(crate) fn run_variants_command(args: &VariantsArgs) -> Result<()> {
    check_variant_names(&args.variants)?;
    anyhow::ensure!(args.jobs >= 1, "--jobs must be at least 1");
    let started = Instant::now();

    // 1. The base session.
    let mut base = prepare_project_session(&args.base, false, None, None)?;
    let load_s = started.elapsed().as_secs_f64();
    let other_setups = skip_ids_with_setup_filter(&base, &[], Some(&args.setup))?;
    let setup_index = base
        .list_setups()
        .iter()
        .position(|setup| setup.name == args.setup || setup.id.to_string() == args.setup)
        .context("the setup filter matched no setup")?;
    let ids = setup_ids(&base, setup_index);
    let Some(position) = ids.iter().position(|id| *id == args.keep_through) else {
        anyhow::bail!(
            "--keep-through {} names no operation of the setup '{}'. The setup holds the ids: {}",
            args.keep_through.raw(),
            args.setup,
            ids.iter()
                .map(|id| id.raw().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    let (prefix, base_tail) = ids.split_at(position + 1);

    std::fs::create_dir_all(&args.output_dir).context(format!(
        "Failed to create output dir: {}",
        args.output_dir.display()
    ))?;
    let scratch = args.output_dir.join(".variants_scratch");
    std::fs::create_dir_all(&scratch).context(format!("Failed to create {}", scratch.display()))?;
    let base_form = saved_form(&base, &scratch.join("base.toml"))?;

    // 2. The prefix, one time. One budget guard and one watch thread for
    // the process: the guard measures the process, so every walk of the
    // command reads the same flag.
    let guard = std::sync::Arc::new(BudgetGuard::new(crate::memory_budget::current()));
    let _watch = guard.watch_with_runaway(crate::memory_budget::exit_on_runaway);
    let mut prefix_skip = other_setups.clone();
    prefix_skip.extend_from_slice(base_tail);
    let walk = {
        let _span = tracing::info_span!("prefix").entered();
        run_generation_plan_under(
            &mut base,
            &PlanWalkOptions {
                scope: Scope::Project,
                resolution: args.resolution,
                skip_ids: prefix_skip,
                feed_modulation: args.feed_modulation,
                modulation_strategy: args.modulation_strategy,
                modulation_feed_scale: args.modulation_feed_scale,
                closing_simulation: false,
                skip_current: true,
                settled: None,
            },
            &guard,
        )?
    };
    for id in prefix {
        let Some((index, tc)) = base.find_toolpath_config_by_id(*id) else {
            continue;
        };
        anyhow::ensure!(
            !tc.enabled || base.result_at(index).is_some(),
            "the prefix operation #{} '{}' has no result, so no variant can start from the prefix",
            id.raw(),
            tc.name
        );
    }
    let prefix_seconds = PrefixSeconds {
        load: load_s,
        generate: walk.generate_s,
        simulate: walk.simulate_s,
        carve: walk.carve_s,
        total: started.elapsed().as_secs_f64(),
    };
    info!(
        seconds = prefix_seconds.total,
        generated = walk.generated,
        simulations = walk.simulations,
        carves = walk.carves,
        "prefix finished"
    );
    let settled = (walk.resolution, walk.feed_modulation);

    // 3. The variants, `--jobs` at a time. Each has its own clone and its
    // own folder.
    let shared = Shared {
        args,
        base: &base,
        base_form: &base_form,
        scratch: &scratch,
        setup_index,
        prefix,
        other_setups: &other_setups,
        settled: &settled,
        guard: &guard,
    };
    let next = AtomicUsize::new(0);
    let records: Mutex<Vec<Option<VariantRecord>>> = Mutex::new(vec![None; args.variants.len()]);
    std::thread::scope(|scope| {
        for _ in 0..args.jobs.min(args.variants.len()) {
            let _worker = scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    let Some((name, project)) = args.variants.get(index) else {
                        break;
                    };
                    let record = {
                        let _span = tracing::info_span!("variant", name = %name).entered();
                        run_variant(&shared, name, project)
                    };
                    if let Ok(mut records) = records.lock()
                        && let Some(slot) = records.get_mut(index)
                    {
                        *slot = Some(record);
                    }
                }
            });
        }
    });
    let records: Vec<VariantRecord> = records
        .into_inner()
        .map_err(|poisoned| anyhow::anyhow!("a variant thread panicked: {poisoned}"))?
        .into_iter()
        .flatten()
        .collect();
    let _ = std::fs::remove_dir_all(&scratch);

    // 4. `variants.json` and the table.
    let file = VariantsFile {
        base: args.base.display().to_string(),
        setup: args.setup.clone(),
        keep_through: args.keep_through,
        prefix: prefix.to_vec(),
        base_tail: base_tail.to_vec(),
        prefix_seconds,
        jobs: args.jobs,
        variants: records,
    };
    let path = args.output_dir.join("variants.json");
    std::fs::write(&path, serde_json::to_string_pretty(&file)?)
        .context(format!("Failed to write {}", path.display()))?;
    info!(path = %path.display(), "Wrote the variants record");
    print_table(&file);

    // An `incomplete` variant ran to the end, so it does not end the
    // command with an error; `variants.json` and the table name it.
    let not_ok = file
        .variants
        .iter()
        .filter(|v| !matches!(v.status, VariantStatus::Ok | VariantStatus::Incomplete))
        .count();
    anyhow::ensure!(
        not_ok == 0 && file.variants.len() == args.variants.len(),
        "{not_ok} of {} variants did not run to the end; {} says why",
        args.variants.len(),
        path.display()
    );
    Ok(())
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use super::*;

    fn form(text: &str) -> toml::Value {
        let mut form: toml::Value = toml::from_str(text).unwrap();
        let table = form.as_table_mut().unwrap();
        if let Some(toml::Value::Array(tools)) = table.remove("tools") {
            let mut by_id = toml::map::Map::new();
            for tool in tools {
                let _ = by_id.insert(tool["id"].to_string(), tool);
            }
            let _ = table.insert("tools".to_owned(), toml::Value::Table(by_id));
        }
        form
    }

    const BASE: &str = r#"
[job]
name = "p"
[[tools]]
id = 0
diameter = 6.0
[[tools]]
id = 1
diameter = 3.0
[[setups]]
name = "A"
[[setups.toolpaths]]
id = 0
name = "rough"
tool_id = 0
[[setups.toolpaths]]
id = 1
name = "finish"
tool_id = 1
"#;

    #[test]
    fn a_new_tail_and_a_new_tail_tool_are_no_difference() {
        let variant = BASE
            .replace("diameter = 3.0", "diameter = 2.0")
            .replace("name = \"finish\"", "name = \"other finish\"");
        assert_eq!(
            difference_outside_tail(&form(BASE), &form(&variant), 0, 1),
            None
        );
    }

    #[test]
    fn a_prefix_change_names_the_operation() {
        let variant = BASE.replace("name = \"rough\"", "name = \"rougher\"");
        let reason = difference_outside_tail(&form(BASE), &form(&variant), 0, 1).unwrap();
        assert!(
            reason.contains("#0 'rough'") && reason.contains("'name'"),
            "{reason}"
        );
    }

    #[test]
    fn a_prefix_tool_change_names_the_tool_and_the_operation() {
        let variant = BASE.replace("diameter = 6.0", "diameter = 8.0");
        let reason = difference_outside_tail(&form(BASE), &form(&variant), 0, 1).unwrap();
        assert!(
            reason.contains("tool #0") && reason.contains("#0 'rough'"),
            "{reason}"
        );
    }

    #[test]
    fn a_change_outside_the_setup_is_named() {
        let variant = BASE.replace("name = \"p\"", "name = \"q\"");
        let reason = difference_outside_tail(&form(BASE), &form(&variant), 0, 1).unwrap();
        assert!(reason.contains("job.name"), "{reason}");
    }

    /// A tail that the multi-tool planner wrote (a planner origin on each
    /// operation, a planned-tier boundary recipe on the fine tier) goes
    /// through the tail commands with no loss: the saved form of the clone
    /// is the saved form of the variant file. Two doors: replace in place
    /// (the tail keeps its ids) and remove + add (the tail has the next
    /// free ids).
    #[test]
    fn the_tail_commands_keep_a_planner_tail() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../planning/fixtures/rivmap100/rivmap100_tiered_finish.toml");
        let text = std::fs::read_to_string(&fixture).expect("the tiered finish fixture");
        assert!(text.contains("[setups.toolpaths.boundary.source.planned_tier_regions]"));
        assert!(text.contains("id = 8\nname = \"Finish tier 0 (R2.0)\""));
        assert!(text.contains("id = 9\nname = \"Finish tier 1 (R1.0)\""));
        let scratch =
            std::env::temp_dir().join(format!("rs_cam_variants_planner_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        // The project files sit beside a copy of the two models, so each
        // relative model path resolves.
        let models = scratch.join("rivmap_export");
        std::fs::create_dir_all(&models).unwrap();
        for model in ["terrain.stl", "rivers_aligned.dxf"] {
            std::fs::copy(
                fixture.parent().unwrap().join("rivmap_export").join(model),
                models.join(model),
            )
            .unwrap();
        }
        let load_text = |name: &str, text: &str| {
            let path = scratch.join(format!("{name}.project.toml"));
            std::fs::write(&path, text).unwrap();
            ProjectSession::load(&path).expect("the project text loads")
        };
        let base = load_text("base", &text);
        let base_form = saved_form(&base, &scratch.join("base.toml")).unwrap();
        let setup_index = 0;
        let prefix_len = setup_ids(&base, setup_index)
            .iter()
            .position(|id| id.raw() == 3)
            .expect("the fixture holds the operation 3")
            + 1;
        assert_eq!(setup_ids(&base, setup_index).len(), prefix_len + 2);

        // In place: another tier-map cell in the recipe of the fine tier.
        let in_place = text.replace("cell_mm = 0.4", "cell_mm = 0.5");
        assert_ne!(in_place, text);
        // Remove and add: the tail takes the next free ids, 10 and 11.
        let renumbered = text
            .replace(
                "id = 8\nname = \"Finish tier 0 (R2.0)\"",
                "id = 10\nname = \"Finish tier 0 (R2.0)\"",
            )
            .replace(
                "id = 9\nname = \"Finish tier 1 (R1.0)\"",
                "id = 11\nname = \"Finish tier 1 (R1.0)\"",
            );
        for (name, variant_text, tail_ids) in [
            ("in_place", in_place, [8, 9]),
            ("renumbered", renumbered, [10, 11]),
        ] {
            let variant = load_text(name, &variant_text);
            let variant_form = saved_form(&variant, &scratch.join(format!("{name}.toml"))).unwrap();
            assert_eq!(
                difference_outside_tail(&base_form, &variant_form, setup_index, prefix_len),
                None,
                "{name}"
            );
            let mut clone = base.clone();
            if let Err(Refusal(reason)) = apply_tail(
                &mut clone,
                &variant,
                &base_form,
                &variant_form,
                setup_index,
                prefix_len,
            ) {
                panic!("{name}: the tail commands refused: {reason}");
            }
            let applied =
                saved_form(&clone, &scratch.join(format!("{name}.applied.toml"))).unwrap();
            assert_eq!(
                first_difference(&variant_form, &applied, ""),
                None,
                "{name}"
            );
            let tail: Vec<usize> = setup_ids(&clone, setup_index)
                .iter()
                .skip(prefix_len)
                .map(|id| id.raw())
                .collect();
            assert_eq!(tail, tail_ids, "{name}");
            for (tier, id) in tail_ids.into_iter().enumerate() {
                let (_, tc) = clone
                    .find_toolpath_config_by_id(ToolpathId::from_raw(id))
                    .expect("the tail operation");
                let origin = tc.planner_origin.as_ref().expect("a planner origin");
                assert_eq!(
                    (usize::from(origin.tier), origin.tier_count),
                    (tier, 2),
                    "{name}"
                );
            }
            let (_, fine) = clone
                .find_toolpath_config_by_id(ToolpathId::from_raw(tail_ids[1]))
                .unwrap();
            assert!(
                matches!(
                    fine.boundary.source,
                    rs_cam_core::compute::config::BoundarySource::PlannedTierRegions { .. }
                ),
                "{name}: the fine tier keeps its planned-tier boundary recipe"
            );
        }

        // A new operation with an id that `AddToolpath` does not give is
        // refused, and the reason names the id to write.
        let wrong_id = text.replace(
            "id = 9\nname = \"Finish tier 1 (R1.0)\"",
            "id = 30\nname = \"Finish tier 1 (R1.0)\"",
        );
        let variant = load_text("wrong_id", &wrong_id);
        let variant_form = saved_form(&variant, &scratch.join("wrong_id.toml")).unwrap();
        let mut clone = base;
        let Err(Refusal(reason)) = apply_tail(
            &mut clone,
            &variant,
            &base_form,
            &variant_form,
            setup_index,
            prefix_len,
        ) else {
            panic!("an id that no command gives must refuse");
        };
        assert!(
            reason.contains("#30") && reason.contains("the id 10"),
            "{reason}"
        );
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn the_plane_fit_gives_the_origin_and_the_steps() {
        // x = 10 - 0.5 * col, a flipped column axis.
        let samples: Vec<(f64, f64, f64)> = (0..4)
            .flat_map(|row| {
                (0..5).map(move |col| (f64::from(col), f64::from(row), 10.0 - 0.5 * f64::from(col)))
            })
            .collect();
        let (x0, per_col, per_row) = fit_plane(&samples).expect("a grid fits");
        assert!((x0 - 10.0).abs() < 1e-9 && (per_col + 0.5).abs() < 1e-9 && per_row.abs() < 1e-9);
        assert_eq!(fit_plane(&samples[..1]), None);
    }
}
