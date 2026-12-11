//! P2: the stock that a plan step carves (`planning/sim_perf_2026-12-09/P_DESIGN.md` 2.2).
//!
//! A `Step::Simulate { upto }` of the generation plan gives the rest
//! operation `upto` its prior stock. A full simulation also makes the cut
//! trace, the checkpoints, the meshes, the deviations and the playback
//! stock, and no reader of the plan step reads them. [`carve_prior_stock`]
//! makes the prior stock of `upto` and its [`SourceStock`] record, and
//! nothing else.
//!
//! # The carve is the stamp of the simulation
//!
//! Each step calls a function of `simulate.rs`, so the carve copies no
//! decision:
//!
//! - the group start stock: `group_start_stock` (a fresh block, the S0
//!   carry, a fresh lateral block);
//! - the S3 stock changes: `apply_group_stock_changes`, with no playback
//!   stock (the per-setup stock does not read it);
//! - a drill entry: `carve_drill_entry`, the analytic removal;
//! - a milled entry: `simulate_toolpath_with_lut_metrics_rapid_checked`,
//!   the metric route of `carve_entry`, with the same cut table, radius,
//!   direction (`FromTop`) and sample step, and with no walk checks. The
//!   route has no mode that keeps no sample (the operator ruling of
//!   2026-10-02 removed it), so the carve drops the samples. The route ends
//!   its replay record on every exit.
//!
//! The playback route (`simulate_toolpath_with_lut_cancel`) is NOT used: on
//! a sloped move it leaves different stock (`A_REPORT.md`,
//! `tests/the_scrub_stock_is_the_mapped_local_stock_a.rs`).
//!
//! The walk checks only read the stock: a contact flush splits a stamp
//! batch earlier and gives the same grid (`metric_walk`). The span paths,
//! the transit moves and the semantic trace reach only the samples. A
//! `MoveIntent::Retract` linear feed is skipped by this route as by the
//! simulation; `retract_intent_move_type_census_w6` holds that no
//! generator emits one.
//!
//! The sentry `tests/a_plan_carve_is_the_simulated_prior_stock_p2.rs`
//! holds that the carve equals `SimulationResult::prior_stocks[upto]` of
//! a full simulation of the same request, by bits.
//!
//! # The carve order
//!
//! The carve walks every group of the request in order up to the group of
//! `upto`, and every entry before the slot of `upto` in that group. It
//! takes no id list (the phantom scan rule of `generation_plan`). The slot
//! is the entry with id `upto` (a stale result that regenerates), or the
//! phantom `(k, upto)` of `SimGroupEntry::phantom_prior_stock`.
//!
//! # The running-stock cache
//!
//! [`PlanStockCache`] holds the stock of the last carve and the key of the
//! walk that made it. A later carve whose walk starts with that key resumes
//! there. The key is the content of each step:
//!
//! - the request: the cell and the stock box;
//! - a group: `hash_group_scalar` (the frame, the box, the stock changes)
//!   and the lateral flag;
//! - a stock change: its record and the identity of each source model;
//! - a carved entry: its id, `carve_digest` (the move geometry), the
//!   positions of its `Retract` linear feeds, `hash_tool` and the identity
//!   of its drill op.
//!
//! Each key destructures its input with no `..`, so a new field of the
//! request does not compile until a person decides whether it moves the
//! stock (risk R7). The cache belongs to the caller, as
//! `sim_prefix::SimPrefixCache` does.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use crate::budget::estimate::Admission;
use crate::compute::sim_prefix::{StockChangeSourceKey, hash_group_scalar, hash_tool};
use crate::compute::simulate::{
    SimGroupEntry, SimToolpathEntry, SimulationError, SimulationRequest, carve_drill_entry,
    group_obstacle_views, group_start_stock,
};
use crate::compute::source_stock::{SourceStock, carve_digest, snapshot_sources};
use crate::compute::stock_carry::{CarrySource, group_is_lateral};
use crate::compute::stock_change::ResolvedStockChange;
use crate::dexel_stock::{StockCutDirection, TriDexelStock};
use crate::ids::ToolpathId;
use crate::ops::drill_op::DrillOp;
use crate::tool::MillingCutter as _;

/// The stock before `upto` carves, and its record.
pub struct PlanCarve {
    /// The consumer of the stock.
    pub upto: ToolpathId,
    /// The stock before `upto` carves.
    pub stock: Arc<TriDexelStock>,
    /// The record that a full simulation of the same request writes for
    /// `upto` (`snapshot_sources`).
    pub source: SourceStock,
    /// The entries this call carved.
    pub entries_carved: usize,
    /// The entries the cache gave, which this call did not carve again.
    pub entries_reused: usize,
}

/// The counters of a [`PlanStockCache`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlanCarveStats {
    /// The carves that asked the cache.
    pub lookups: u64,
    /// The lookups that resumed from the held stock.
    pub hits: u64,
    /// The entries that the hits did not carve again.
    pub entries_reused: u64,
    /// The lookups that found a held stock whose key did not match.
    pub misses: u64,
}

/// The running stock between the carves of one plan (module doc).
#[derive(Default)]
pub struct PlanStockCache {
    state: Option<PlanCarveState>,
    stats: PlanCarveStats,
}

impl PlanStockCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The counters so far.
    #[must_use]
    pub fn stats(&self) -> PlanCarveStats {
        self.stats
    }

    /// Drop the held stock. The counters stay.
    pub fn clear(&mut self) {
        self.state = None;
    }

    /// True when the cache holds a stock.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.state.is_some()
    }
}

/// The held stock and the key of the walk that made it.
struct PlanCarveState {
    head: RequestKey,
    steps: Vec<CarveStepKey>,
    /// The group the held stock belongs to.
    resume_group: usize,
    /// The entries of `resume_group` that the held stock holds.
    resume_entry: usize,
    group_stock: TriDexelStock,
    carry: Option<CarrySource>,
}

/// The request inputs that move the stock of every group.
#[derive(PartialEq)]
struct RequestKey {
    cell_bits: u64,
    stock_bbox_bits: [u64; 6],
}

impl RequestKey {
    fn of(request: &SimulationRequest) -> Self {
        // No `..` (R7).
        let SimulationRequest {
            // Each group is keyed as a step.
            groups: _,
            stock_bbox,
            resolution,
            // The carve does not read the top: the box holds the stock.
            stock_top_z: _,
            // Only the samples read these, and the carve drops them.
            spindle_rpm: _,
            rapid_feed_mm_min: _,
            // The deviations, the cycle time and the display mesh are not
            // made: the plan carve takes a `Batch` request.
            reads: _,
            kinematics: _,
        } = request;
        Self {
            cell_bits: resolution.to_bits(),
            stock_bbox_bits: [
                stock_bbox.min.x.to_bits(),
                stock_bbox.min.y.to_bits(),
                stock_bbox.min.z.to_bits(),
                stock_bbox.max.x.to_bits(),
                stock_bbox.max.y.to_bits(),
                stock_bbox.max.z.to_bits(),
            ],
        }
    }
}

/// One step of the carve walk, in the request.
enum StepRef<'r> {
    Group(&'r SimGroupEntry),
    StockChange(&'r ResolvedStockChange),
    Carve(&'r SimToolpathEntry),
}

/// The key of one step (module doc).
enum CarveStepKey {
    Group {
        scalar: u64,
        lateral: bool,
    },
    StockChange {
        setup_id: crate::ids::SetupId,
        id: crate::ids::StockChangeId,
        effect: u64,
        sources: Vec<StockChangeSourceKey>,
    },
    Carve {
        id: ToolpathId,
        output: u64,
        retracts: u64,
        tool: u64,
        drill: Option<Weak<DrillOp>>,
    },
}

/// The digest of the move positions that the metric route skips: a linear
/// feed with `MoveIntent::Retract`. `carve_digest` does not read the
/// intent.
fn retract_digest(toolpath: &crate::toolpath::Toolpath) -> u64 {
    let mut hasher = DefaultHasher::new();
    for (index, motion) in toolpath.moves.iter().enumerate() {
        if matches!(motion.intent, crate::toolpath::MoveIntent::Retract)
            && matches!(motion.move_type, crate::toolpath::MoveType::Linear { .. })
        {
            index.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn group_key(group: &SimGroupEntry) -> CarveStepKey {
    // No `..` (R7).
    let SimGroupEntry {
        // Each entry is keyed as a step.
        toolpaths: _,
        // A per-setup stock is carved `FromTop`; the scalar holds it too.
        direction: _,
        // In the scalar.
        local_stock_bbox: _,
        local_to_global: _,
        // Each change is keyed as a step; the scalar holds them too.
        stock_changes: _,
        // The slot of the consumer, not an input of the stock.
        phantom_prior_stock: _,
        // The carve refuses an unresolved set before it starts, and a set
        // moves no stock.
        obstacles: _,
    } = group;
    CarveStepKey::Group {
        scalar: hash_group_scalar(group),
        lateral: group_is_lateral(group),
    }
}

fn stock_change_key(resolved: &ResolvedStockChange) -> CarveStepKey {
    let ResolvedStockChange {
        setup_id,
        change,
        sources,
    } = resolved;
    CarveStepKey::StockChange {
        setup_id: *setup_id,
        id: change.id,
        effect: resolved.effect_digest(),
        sources: sources.iter().map(StockChangeSourceKey::new).collect(),
    }
}

fn carve_key(entry: &SimToolpathEntry) -> CarveStepKey {
    // No `..` (R7).
    let SimToolpathEntry {
        id,
        annotated,
        tool,
        drill_op,
        // Labels.
        name: _,
        tool_summary: _,
        tool_id: _,
        // Only the samples read these, and the carve drops them.
        flute_count: _,
        semantic_trace: _,
        spindle_rpm: _,
        metrics_not_applicable: _,
        operation_config_hash: _,
        // Only the walk checks read the head, and the carve runs none.
        head: _,
    } = entry;
    let mut hasher = DefaultHasher::new();
    hash_tool(&mut hasher, tool);
    CarveStepKey::Carve {
        id: *id,
        output: carve_digest(&annotated.toolpath),
        retracts: retract_digest(&annotated.toolpath),
        tool: hasher.finish(),
        drill: drill_op.as_ref().map(Arc::downgrade),
    }
}

impl CarveStepKey {
    fn of(step: &StepRef<'_>) -> Self {
        match step {
            StepRef::Group(group) => group_key(group),
            StepRef::StockChange(resolved) => stock_change_key(resolved),
            StepRef::Carve(entry) => carve_key(entry),
        }
    }

    fn matches(&self, step: &StepRef<'_>) -> bool {
        match (self, step) {
            (Self::Group { scalar, lateral }, StepRef::Group(group)) => {
                *scalar == hash_group_scalar(group) && *lateral == group_is_lateral(group)
            }
            (
                Self::StockChange {
                    setup_id,
                    id,
                    effect,
                    sources,
                },
                StepRef::StockChange(resolved),
            ) => {
                *setup_id == resolved.setup_id
                    && *id == resolved.change.id
                    && *effect == resolved.effect_digest()
                    && sources.len() == resolved.sources.len()
                    && sources
                        .iter()
                        .zip(&resolved.sources)
                        .all(|(key, source)| key.matches(source))
            }
            (
                Self::Carve {
                    id,
                    output,
                    retracts,
                    tool,
                    drill,
                },
                StepRef::Carve(entry),
            ) => {
                let mut hasher = DefaultHasher::new();
                hash_tool(&mut hasher, &entry.tool);
                let drill_same = match (drill, entry.drill_op.as_ref()) {
                    (None, None) => true,
                    (Some(weak), Some(live)) => {
                        weak.upgrade().is_some_and(|up| Arc::ptr_eq(&up, live))
                    }
                    (Some(_), None) | (None, Some(_)) => false,
                };
                *id == entry.id
                    && *tool == hasher.finish()
                    && drill_same
                    && *output == carve_digest(&entry.annotated.toolpath)
                    && *retracts == retract_digest(&entry.annotated.toolpath)
            }
            (Self::Group { .. }, StepRef::StockChange(_) | StepRef::Carve(_))
            | (Self::StockChange { .. }, StepRef::Group(_) | StepRef::Carve(_))
            | (Self::Carve { .. }, StepRef::Group(_) | StepRef::StockChange(_)) => false,
        }
    }
}

/// The slot of `upto`: `(group, k)`, the stock after `toolpaths[0..k]` of
/// that group.
fn slot_of(request: &SimulationRequest, upto: ToolpathId) -> Option<(usize, usize)> {
    request.groups.iter().enumerate().find_map(|(g, group)| {
        group
            .toolpaths
            .iter()
            .position(|entry| entry.id == upto)
            .or_else(|| match group.phantom_prior_stock {
                Some((k, id)) if id == upto => Some(k.min(group.toolpaths.len())),
                Some(_) | None => None,
            })
            .map(|k| (g, k))
    })
}

/// The steps of the carve up to the slot, in order.
fn walk(request: &SimulationRequest, slot: (usize, usize)) -> Vec<StepRef<'_>> {
    let (slot_group, slot_k) = slot;
    let mut out = Vec::new();
    for (g, group) in request.groups.iter().enumerate().take(slot_group + 1) {
        out.push(StepRef::Group(group));
        for resolved in &group.stock_changes {
            out.push(StepRef::StockChange(resolved));
        }
        let end = if g == slot_group {
            slot_k
        } else {
            group.toolpaths.len()
        };
        out.extend(group.toolpaths.iter().take(end).map(StepRef::Carve));
    }
    out
}

/// The prior stock of `upto`, and its record. Only that (module doc).
///
/// `Ok(None)`: the request holds no slot for `upto`. The phantom scan
/// latched on an earlier operation with no result.
///
/// Sim perf item C: the carve takes the [`Admission`] of the memory
/// preflight (`budget::estimate::admit` on the need of the full run of
/// `request`), so no carve starts without the preflight. The carve builds
/// no display mesh, so it does not read the stride.
///
/// # Errors
/// - [`SimulationError::ObstacleRefused`] for a group whose obstacles do
///   not resolve, as the simulation refuses it;
/// - a stock change that cannot apply (S3);
/// - [`SimulationError::Cancelled`] when `cancel` is set.
pub fn carve_prior_stock(
    request: &SimulationRequest,
    _admission: Admission,
    upto: ToolpathId,
    cache: &mut PlanStockCache,
    cancel: &AtomicBool,
) -> Result<Option<PlanCarve>, SimulationError> {
    let Some(slot) = slot_of(request, upto) else {
        return Ok(None);
    };
    // K1: refuse as the simulation does, before any carve.
    let _views = group_obstacle_views(request)?;

    let steps = walk(request, slot);
    let head = RequestKey::of(request);
    cache.stats.lookups += 1;
    let resumed = match cache.state.take() {
        Some(state)
            if state.head == head
                && state.steps.len() <= steps.len()
                && state
                    .steps
                    .iter()
                    .zip(&steps)
                    .all(|(key, step)| key.matches(step)) =>
        {
            Some(state)
        }
        Some(_) => {
            cache.stats.misses += 1;
            None
        }
        None => None,
    };

    let sample_step_mm = crate::budget::estimate::trace_sample_step_mm(request.resolution);
    let (start_group, start_entry, mut held_stock, mut carry, reused) = match resumed {
        Some(state) => {
            cache.stats.hits += 1;
            let reused = state
                .steps
                .iter()
                .filter(|key| matches!(key, CarveStepKey::Carve { .. }))
                .count();
            cache.stats.entries_reused += reused as u64;
            (
                state.resume_group,
                state.resume_entry,
                Some(state.group_stock),
                state.carry,
                reused,
            )
        }
        None => (0, 0, None, None, 0),
    };

    let (slot_group, slot_k) = slot;
    let mut entries_carved = 0usize;
    let mut slot_stock = None;
    for (g, group) in request
        .groups
        .iter()
        .enumerate()
        .take(slot_group + 1)
        .skip(start_group)
    {
        let lateral = group_is_lateral(group);
        let local_bbox = group
            .local_stock_bbox
            .as_ref()
            .unwrap_or(&request.stock_bbox);
        let (mut group_stock, first) = match held_stock.take() {
            Some(stock) if g == start_group => (stock, start_entry),
            Some(_) | None => {
                let (mut stock, _carry) = group_start_stock(
                    carry.as_ref(),
                    request,
                    group,
                    local_bbox,
                    lateral,
                    &mut |_: &str| {},
                );
                if !group.stock_changes.is_empty() {
                    let _volumes = crate::compute::stock_change_apply::apply_group_stock_changes(
                        &mut stock, group,
                    )?;
                }
                (stock, 0)
            }
        };
        let end = if g == slot_group {
            slot_k
        } else {
            group.toolpaths.len()
        };
        for entry in group.toolpaths.iter().take(end).skip(first) {
            if cancel.load(Ordering::SeqCst) {
                return Err(SimulationError::Cancelled);
            }
            carve_one(&mut group_stock, entry, request, sample_step_mm, cancel)?;
            entries_carved += 1;
        }
        if g == slot_group {
            slot_stock = Some(group_stock);
            break;
        }
        // S0: the final stock of a Z-axis group starts the next one.
        if !lateral {
            carry = Some(CarrySource {
                group_ordinal: g,
                stock: Arc::new(group_stock),
                frame: group.local_to_global.clone(),
            });
        }
    }
    let Some(group_stock) = slot_stock else {
        // `slot_of` found the slot in a group of the request, so the loop
        // reaches it. A held stock beyond the slot cannot match (the key is
        // a prefix of the walk).
        return Ok(None);
    };

    let stock = Arc::new(group_stock.clone());
    let source = snapshot_sources(
        request,
        &std::collections::HashMap::from([(upto, Arc::clone(&stock))]),
    )
    .remove(&upto)
    .unwrap_or_default();

    cache.state = Some(PlanCarveState {
        head,
        steps: steps.iter().map(CarveStepKey::of).collect(),
        resume_group: slot_group,
        resume_entry: slot_k,
        group_stock,
        carry,
    });

    Ok(Some(PlanCarve {
        upto,
        stock,
        source,
        entries_carved,
        entries_reused: reused,
    }))
}

/// Carve one entry into the group stock, as `carve_entry` does, and keep no
/// record of it (module doc).
fn carve_one(
    group_stock: &mut TriDexelStock,
    entry: &SimToolpathEntry,
    request: &SimulationRequest,
    sample_step_mm: f64,
    cancel: &AtomicBool,
) -> Result<(), SimulationError> {
    // Per-setup stocks are always carved from the top (`carve_entry`).
    let direction = StockCutDirection::FromTop;
    if let Some(drill) = entry.drill_op.as_ref() {
        carve_drill_entry(group_stock, drill, direction);
        return Ok(());
    }
    let toolpath = &entry.annotated.toolpath;
    // G-SIMCORE (P22-0a): the stamp cuts with the blade ring only.
    let lut = crate::tool::body::cut_table(
        entry.tool.as_ref(),
        crate::stock::radial_profile::LUT_SAMPLES,
    );
    let _samples = group_stock
        .simulate_toolpath_with_lut_metrics_rapid_checked(
            toolpath,
            &lut,
            entry.tool.as_ref(),
            entry.tool.radius(),
            direction,
            entry.id,
            entry.spindle_rpm.unwrap_or(request.spindle_rpm),
            entry.flute_count,
            request.rapid_feed_mm_min,
            sample_step_mm,
            None,
            &[],
            &[],
            true,
            &|| cancel.load(Ordering::SeqCst),
            None,
        )
        .map_err(|_cancelled| SimulationError::Cancelled)?;
    Ok(())
}
