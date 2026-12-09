//! The one stored simulation resolution, and the rule that says when a
//! rest snapshot or a rest result is current (G-RESTRES, G-RESTSTALE).
//!
//! `planning/rest_stock_identity_2026-09-24/PLAN.md` §3, with the operator
//! rulings of 2026-09-24 in its §7:
//!
//! - ONE project value sets the cell of EVERY simulation: a plan prefix,
//!   the closing full simulation, a plain Run Simulation, the CLI. The
//!   project file stores it; `Auto` is a mode and is worked out over the
//!   whole project, never per plan scope or per request.
//! - A rest result whose recorded source stock no longer matches the
//!   project is DROPPED, so its row reads WAIT.
//!
//! # The rule
//!
//! A [`SourceStock`] is current for a consumer when all three hold:
//!
//! 1. its cell is [`ProjectSession::simulation_resolution_mm`];
//! 2. every toolpath it carved is still enabled, still holds a result, and
//!    that result carries the same moves;
//! 3. every enabled toolpath before the consumer (all earlier setups, then
//!    the rows above it) whose result has simulated motion is in the list.
//!
//! S2 adds the stock changes to rules 2 and 3: every stock change the
//! record applied still exists, is enabled and has the same effect digest,
//! and every enabled stock change of an earlier setup or of the consumer's
//! own setup is in the list.
//!
//! [`ProjectSession::snapshot_is_current`] asks it of a `prior_stocks`
//! snapshot, and the plan, the card and `start` read that answer.
//! [`ProjectSession::rest_results_out_of_date`] asks it of every rest
//! result, and `try_with_effects` drops the hits after every command.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::compute::config::StockSource;
use crate::compute::simulate::contributes_simulated_motion;
use crate::compute::source_stock::{SourceEntry, SourceStock};
use crate::ids::ToolpathId;
use crate::session::ProjectSession;

/// The stored simulation cell size.
///
/// The project file writes `[job.simulation] resolution_mm = <mm>` for
/// [`Self::Fixed`] and omits the key for [`Self::Auto`]. A file with no key
/// therefore loads as `Auto`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimulationResolution {
    /// Work the cell out from the project: see
    /// [`ProjectSession::simulation_resolution_mm`].
    #[default]
    Auto,
    /// This cell size, in mm.
    Fixed(f64),
}

/// The finest cell the rules may ask for, in mm. Below it the dexel grid
/// costs more than the detail it resolves.
pub const RESOLUTION_FLOOR_MM: f64 = 0.02;

/// The coarsest cell the tool rule may give, in mm.
const TOOL_RULE_CEILING_MM: f64 = 0.5;

/// Why a snapshot cannot seed a rest operation.
#[derive(Debug, Clone, PartialEq)]
pub enum SnapshotMiss {
    /// The session holds no snapshot for the consumer.
    Missing,
    /// The snapshot was simulated at another cell size.
    OtherCell {
        /// The cell the snapshot was simulated at, in mm.
        snapshot_mm: f64,
        /// The project's cell, in mm.
        project_mm: f64,
    },
    /// A toolpath the snapshot carved has changed, or a toolpath it did not
    /// carve now cuts before the consumer.
    SourceMoved {
        /// The name of the first toolpath that differs.
        toolpath: String,
    },
    /// S2: a stock change the snapshot applied has changed or gone, or an
    /// enabled stock change it did not apply now acts before the consumer.
    StockChangeMoved {
        /// The name of the setup that holds the change.
        setup: String,
        /// The name of the change, or `#<id>` when it has no name or no
        /// longer exists.
        change: String,
    },
}

impl SnapshotMiss {
    /// One sentence for the refusal and the hover.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Missing => "no simulated stock snapshot exists for it".to_owned(),
            Self::OtherCell {
                snapshot_mm,
                project_mm,
            } => format!(
                "the simulated stock is at {snapshot_mm:.3} mm cells and the project \
                 resolution is {project_mm:.3} mm"
            ),
            Self::SourceMoved { toolpath } => {
                format!("'{toolpath}' changed after the stock was simulated")
            }
            Self::StockChangeMoved { setup, change } => format!(
                "the stock change '{change}' of setup '{setup}' changed after the stock \
                 was simulated"
            ),
        }
    }
}

/// The `Auto` tool rule for a smallest tool radius over a stock box, in mm.
///
/// The ONE copy of the rule (B2). `ProjectSession::simulation_resolution_mm`
/// calls it with the radius over every enabled operation;
/// `session::compute::auto_resolution_for_groups` calls it with the radius
/// over the simulated groups. The rule:
///
/// - 5 cells across the smallest tool radius, clamped to
///   [`RESOLUTION_FLOOR_MM`] ..= `TOOL_RULE_CEILING_MM`; no finite radius
///   gives the ceiling;
/// - no finer than the grid cap of
///   [`crate::budget::GridCapRole::AutoResolution`] allows over the stock
///   XY footprint, floor [`RESOLUTION_FLOOR_MM`].
pub(crate) fn auto_tool_rule_for_radius(
    min_radius: f64,
    stock_bbox: &crate::geo::BoundingBox3,
) -> f64 {
    let from_tool = if min_radius.is_finite() {
        (min_radius / 5.0).clamp(RESOLUTION_FLOOR_MM, TOOL_RULE_CEILING_MM)
    } else {
        TOOL_RULE_CEILING_MM
    };
    let sx = stock_bbox.max.x - stock_bbox.min.x;
    let sy = stock_bbox.max.y - stock_bbox.min.y;
    let from_grid = crate::budget::grid::cell_for_cap(
        sx,
        sy,
        crate::budget::GridCapRole::AutoResolution.cell_cap(),
    )
    .max(RESOLUTION_FLOOR_MM);
    from_tool.max(from_grid)
}

impl ProjectSession {
    /// The stored simulation resolution.
    #[must_use]
    pub fn simulation_resolution(&self) -> SimulationResolution {
        self.simulation_resolution
    }

    /// The cell size, in mm, every simulation of this project runs at.
    ///
    /// `Fixed` answers its value. `Auto` answers the finer of two rules,
    /// both over the WHOLE project:
    ///
    /// - the tool rule: the smallest tool radius over enabled operations
    ///   (generated or not) / 5, clamped to [0.02, 0.5] mm, then made no
    ///   finer than the `AutoResolution` grid cap allows;
    /// - the rest rule ([`Self::rest_resolution_required_mm`]).
    ///
    /// The answer depends on no plan scope and no request, so the GUI, MCP
    /// and the CLI read one number for one project state.
    #[must_use]
    pub fn simulation_resolution_mm(&self) -> f64 {
        self.resolution_mm(self.simulation_resolution)
    }

    /// The cell size, in mm, that `resolution` gives for this project.
    ///
    /// The ONE rule (F020). [`Self::simulation_resolution_mm`] calls it with
    /// the stored value. `run_simulation` calls it with
    /// `SimulationOptions::resolution`.
    #[must_use]
    pub(crate) fn resolution_mm(&self, resolution: SimulationResolution) -> f64 {
        match resolution {
            SimulationResolution::Fixed(mm) => mm,
            SimulationResolution::Auto => {
                let tool_rule = self.auto_tool_rule_mm();
                match self.rest_resolution_required_mm() {
                    Some(rest) => tool_rule.min(rest),
                    None => tool_rule,
                }
            }
        }
    }

    /// The coarsest cell that still resolves the rest the project machines,
    /// in mm, or `None` when no enabled operation starts from remaining
    /// stock.
    ///
    /// R1 (2026-09-18): the rest tool's TIP radius / 5, floor
    /// [`RESOLUTION_FLOOR_MM`], the finest over every enabled
    /// `FromRemainingStock` operation in the project.
    #[must_use]
    pub fn rest_resolution_required_mm(&self) -> Option<f64> {
        let mut finest: Option<f64> = None;
        for tc in self
            .toolpath_configs
            .iter()
            .filter(|tc| tc.enabled && tc.stock_source == StockSource::FromRemainingStock)
        {
            let Some(tool) = self.toolpath_tool(tc) else {
                continue;
            };
            let needed = ((tool.diameter / 2.0) / 5.0).max(RESOLUTION_FLOOR_MM);
            finest = Some(finest.map_or(needed, |held: f64| held.min(needed)));
        }
        finest
    }

    /// The tool rule of [`Self::simulation_resolution_mm`], over the tools
    /// of every enabled operation.
    fn auto_tool_rule_mm(&self) -> f64 {
        let used: HashSet<crate::ids::ToolId> = self
            .toolpath_configs
            .iter()
            .filter(|tc| tc.enabled)
            .filter_map(|tc| tc.tool_id)
            .collect();
        let min_radius = self
            .tools
            .iter()
            .filter(|t| used.contains(&t.id))
            .map(|t| t.diameter / 2.0)
            .fold(f64::INFINITY, f64::min);
        auto_tool_rule_for_radius(min_radius, &self.stock_bbox())
    }

    /// Is the session's `prior_stocks` snapshot for `id` the one the
    /// current project would make?
    ///
    /// # Errors
    /// The [`SnapshotMiss`] that says why not.
    pub fn snapshot_is_current(&self, id: ToolpathId) -> Result<(), SnapshotMiss> {
        self.current_prior_snapshot(id).map(|_| ())
    }

    /// THE read rule of the prior stock of a rest operation (P2,
    /// constraint 4): the snapshot of `id` whose record is current. It
    /// tries the simulation's snapshot first, then the plan's
    /// ([`super::PlanSnapshot`]). The rule is [`Self::source_is_current`];
    /// no second rule exists. When both are current, they are equal
    /// (`a_plan_carve_is_the_simulated_prior_stock_p2`).
    ///
    /// # Errors
    /// The [`SnapshotMiss`] of the simulation's pair when it exists, else
    /// of the plan's pair, else [`SnapshotMiss::Missing`].
    pub(crate) fn current_prior_snapshot(
        &self,
        id: ToolpathId,
    ) -> Result<
        (
            &std::sync::Arc<crate::dexel_stock::TriDexelStock>,
            &SourceStock,
        ),
        SnapshotMiss,
    > {
        let simulated = self.simulation.as_ref().and_then(|sim| {
            sim.prior_stocks
                .get(&id)
                .zip(sim.prior_stock_sources.get(&id))
        });
        let simulated_miss = match simulated {
            Some((stock, source)) => match self.source_is_current(id, source) {
                Ok(()) => return Ok((stock, source)),
                Err(miss) => Some(miss),
            },
            None => None,
        };
        let planned = self.plan_stocks.get(&id);
        let planned_miss = match planned {
            Some(snapshot) => match self.source_is_current(id, &snapshot.source) {
                Ok(()) => return Ok((&snapshot.stock, &snapshot.source)),
                Err(miss) => Some(miss),
            },
            None => None,
        };
        Err(simulated_miss
            .or(planned_miss)
            .unwrap_or(SnapshotMiss::Missing))
    }

    /// The rule in the module doc, for one consumer and one record.
    ///
    /// # Errors
    /// The [`SnapshotMiss`] that says why the record is not current.
    pub fn source_is_current(
        &self,
        consumer: ToolpathId,
        source: &SourceStock,
    ) -> Result<(), SnapshotMiss> {
        let project_mm = self.simulation_resolution_mm();
        if source.cell_mm.to_bits() != project_mm.to_bits() {
            return Err(SnapshotMiss::OtherCell {
                snapshot_mm: source.cell_mm,
                project_mm,
            });
        }
        // (2) every carved toolpath and every applied stock change is
        // unchanged.
        let mut applied: HashSet<(crate::ids::SetupId, crate::ids::StockChangeId)> = HashSet::new();
        for entry in &source.after {
            let entry = match entry {
                SourceEntry::Carved(carved) => carved,
                SourceEntry::StockChange(applied_change) => {
                    self.stock_change_is_current(applied_change)?;
                    let _ = applied.insert((applied_change.setup_id, applied_change.id));
                    continue;
                }
            };
            let moved = || SnapshotMiss::SourceMoved {
                toolpath: self
                    .find_toolpath_config_by_id(entry.id)
                    .map_or_else(|| format!("#{}", entry.id.raw()), |(_, tc)| tc.name.clone()),
            };
            let Some((index, tc)) = self.find_toolpath_config_by_id(entry.id) else {
                return Err(moved());
            };
            if !tc.enabled {
                return Err(moved());
            }
            let Some(result) = self.results.get(&index) else {
                return Err(moved());
            };
            if !entry.matches(result.annotated()) {
                return Err(moved());
            }
        }
        // (3) nothing new cuts or changes the stock before the consumer.
        for (setup, change) in self.stock_changes_before(consumer) {
            if !applied.contains(&(setup.id, change.id)) {
                return Err(stock_change_moved(setup, change.id, Some(change)));
            }
        }
        let carved: HashSet<ToolpathId> = source
            .after
            .iter()
            .filter_map(SourceEntry::toolpath_id)
            .collect();
        for index in self.carve_order_before(consumer) {
            let Some(tc) = self.toolpath_configs.get(index) else {
                continue;
            };
            if !tc.enabled || carved.contains(&tc.id) {
                continue;
            }
            let cuts = self
                .results
                .get(&index)
                .is_some_and(|r| contributes_simulated_motion(r.annotated().toolpath.moves.len()));
            if cuts {
                return Err(SnapshotMiss::SourceMoved {
                    toolpath: tc.name.clone(),
                });
            }
        }
        Ok(())
    }

    /// The record a simulation of the project AS IT STANDS would write for
    /// `consumer`'s snapshot, or `None` when an enabled toolpath before it
    /// holds no result (the snapshot cannot exist yet).
    ///
    /// The rule's own answer, for a test that hands the session a snapshot
    /// it built by hand, and for a reader that wants to show what a current
    /// snapshot would carve.
    #[must_use]
    pub fn expected_source(&self, consumer: ToolpathId) -> Option<SourceStock> {
        let waits = self.carve_order_before(consumer).into_iter().any(|index| {
            self.toolpath_configs
                .get(index)
                .is_some_and(|tc| tc.enabled && !self.results.contains_key(&index))
        });
        if waits {
            return None;
        }
        self.carved_sources(&HashSet::from([consumer]), &[])
            .remove(&consumer)
    }

    /// The record of the stock a simulation of the project as it stands
    /// carves before each of `consumers`, in one walk.
    ///
    /// The walk of `carve_order_before`, with each setup's enabled stock
    /// changes (S2) before its own rows. An enabled toolpath with no result
    /// is not in a record: the simulator does not carve it. Nor is a
    /// toolpath in `skipped`, the `SimulationOptions::skip_ids` of the run
    /// the record describes. Each carved toolpath is hashed once, whatever
    /// the number of consumers.
    ///
    /// The feed modulation pass (B5) records one per modulated toolpath.
    pub(crate) fn carved_sources(
        &self,
        consumers: &HashSet<ToolpathId>,
        skipped: &[ToolpathId],
    ) -> std::collections::HashMap<ToolpathId, SourceStock> {
        let cell_mm = self.simulation_resolution_mm();
        let mut out = std::collections::HashMap::new();
        let mut after = Vec::new();
        for setup in &self.setups {
            if out.len() == consumers.len() {
                break;
            }
            for change in setup.stock_changes.iter().filter(|c| c.enabled) {
                after.push(SourceEntry::StockChange(
                    crate::compute::source_stock::StockChangeEntry {
                        setup_id: setup.id,
                        id: change.id,
                        effect: change.effect_digest(),
                    },
                ));
            }
            for &index in &setup.toolpath_indices {
                let Some(tc) = self.toolpath_configs.get(index) else {
                    continue;
                };
                if consumers.contains(&tc.id) {
                    let _ = out.insert(
                        tc.id,
                        SourceStock {
                            cell_mm,
                            after: after.clone(),
                        },
                    );
                }
                if !tc.enabled || skipped.contains(&tc.id) {
                    continue;
                }
                // G-RESTLEVELS: both builders carve an empty result too (with
                // no change), so the record lists it.
                if let Some(result) = self.results.get(&index) {
                    after.push(SourceEntry::of(tc.id, result.annotated()));
                }
            }
        }
        out
    }

    /// Every ENABLED stock change the simulator applies before `consumer`
    /// carves: the changes of every earlier setup, then of the consumer's
    /// own setup (S2). A setup applies its changes before its first row,
    /// so the consumer's own setup counts whatever its row position. The
    /// walk mirrors [`Self::carve_order_before`], lateral setups included.
    fn stock_changes_before(
        &self,
        consumer: ToolpathId,
    ) -> Vec<(
        &crate::session::SetupData,
        &crate::compute::stock_change::StockChange,
    )> {
        let mut out = Vec::new();
        for setup in &self.setups {
            out.extend(
                setup
                    .stock_changes
                    .iter()
                    .filter(|c| c.enabled)
                    .map(|c| (setup, c)),
            );
            let owns_consumer = setup.toolpath_indices.iter().any(|&index| {
                self.toolpath_configs
                    .get(index)
                    .is_some_and(|tc| tc.id == consumer)
            });
            if owns_consumer {
                break;
            }
        }
        out
    }

    /// Rule (2) for one applied stock change: the change still exists in
    /// its setup, is enabled, and has the same effect.
    fn stock_change_is_current(
        &self,
        applied: &crate::compute::source_stock::StockChangeEntry,
    ) -> Result<(), SnapshotMiss> {
        let Some(setup) = self.setups.iter().find(|s| s.id == applied.setup_id) else {
            return Err(SnapshotMiss::StockChangeMoved {
                setup: format!("#{}", applied.setup_id),
                change: format!("#{}", applied.id.raw()),
            });
        };
        let change = setup.stock_changes.iter().find(|c| c.id == applied.id);
        match change {
            Some(change) if change.enabled && change.effect_digest() == applied.effect => Ok(()),
            _ => Err(stock_change_moved(setup, applied.id, change)),
        }
    }

    /// Every toolpath index the simulator carves before `consumer`: all rows
    /// of every earlier setup, then the rows above it in its own setup.
    ///
    /// The rows are in carve order, disabled rows included. The snapshot
    /// rule (3) reads this walk, and so does the GUI when it names the
    /// operation a blocked rest operation waits on (D11). Do not write a
    /// second walk.
    #[must_use]
    pub fn carve_order_before(&self, consumer: ToolpathId) -> Vec<usize> {
        let mut out = Vec::new();
        for setup in &self.setups {
            for &index in &setup.toolpath_indices {
                if self
                    .toolpath_configs
                    .get(index)
                    .is_some_and(|tc| tc.id == consumer)
                {
                    return out;
                }
                out.push(index);
            }
        }
        out
    }

    /// Every rest result whose recorded source stock no longer matches the
    /// project.
    ///
    /// A result with no record (`stats.source_stock == None`) is not
    /// judged: a real rest generation always records one, so `None` names
    /// a result built by hand in a test.
    #[must_use]
    pub fn rest_results_out_of_date(&self) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        for (&index, result) in &self.results {
            let Some(tc) = self.toolpath_configs.get(index) else {
                continue;
            };
            if tc.stock_source != StockSource::FromRemainingStock {
                continue;
            }
            let Some(source) = result.stats.source_stock.as_ref() else {
                continue;
            };
            if self.source_is_current(tc.id, source).is_err() {
                let _ = out.insert(index);
            }
        }
        out
    }

    /// Drop every out-of-date rest result, and walk its dependents.
    ///
    /// The drop bumps each revision, so the `Effects` of the command that
    /// ran this reports the hits. The walk is the pure one: it drops
    /// dependents and touches no simulation. Runs to a fixpoint, because a
    /// drop can make a later record name a toolpath that no longer holds a
    /// result.
    pub(crate) fn drop_out_of_date_rest_results(&mut self) {
        loop {
            let hits = self.rest_results_out_of_date();
            if hits.is_empty() {
                break;
            }
            for &index in &hits {
                let _ = self.drop_result(index);
            }
            let _ = self.walk_output_dependents(hits.clone(), hits);
        }
        self.refresh_source_pointers();
    }

    /// Point every recorded source entry at the `Arc` the session holds now,
    /// where that `Arc` carries the same moves.
    ///
    /// The comparison hashes a toolpath only when its pointer differs from
    /// the one recorded. A result that was swapped for an equal one (the
    /// feed modulation after each simulation, an equal regenerate) would
    /// otherwise be hashed on every command and on every frame the card
    /// reads an edge state.
    pub(super) fn refresh_source_pointers(&mut self) {
        let current: std::collections::HashMap<
            ToolpathId,
            std::sync::Arc<crate::trace::toolpath_spans::AnnotatedToolpath>,
        > = self
            .results
            .iter()
            .filter_map(|(&index, result)| {
                self.toolpath_configs
                    .get(index)
                    .map(|tc| (tc.id, std::sync::Arc::clone(result.annotated())))
            })
            .collect();
        let refresh = |source: &mut SourceStock| {
            for entry in &mut source.after {
                if let SourceEntry::Carved(carved) = entry
                    && let Some(arc) = current.get(&carved.id)
                {
                    carved.refresh(arc);
                }
            }
        };
        for result in self.results.values_mut() {
            if let Some(source) = result.stats.source_stock.as_mut() {
                refresh(source);
            }
            // B5: the stock record of a modulated slot.
            if let crate::session::ResultProvenance::Modulated { source, .. } =
                &mut result.provenance
            {
                refresh(source);
            }
        }
        if let Some(sim) = self.simulation.as_mut() {
            for source in sim.prior_stock_sources.values_mut() {
                refresh(source);
            }
        }
        // P2: the records of the plan stocks.
        for snapshot in self.plan_stocks.values_mut() {
            refresh(&mut snapshot.source);
        }
    }

    /// The refusal every surface gives when the stored cell cannot resolve
    /// the rest the project machines, or `None` when it can.
    ///
    /// Only a `Fixed` value can be too coarse: `Auto` takes the finer of
    /// its tool rule and the rest rule. The GUI asks the operator (R1); MCP
    /// and the CLI refuse with this sentence, and never wait on a click.
    #[must_use]
    pub fn rest_resolution_refusal(&self) -> Option<String> {
        let SimulationResolution::Fixed(mm) = self.simulation_resolution else {
            return None;
        };
        let required = self.rest_resolution_required_mm()?;
        (mm > required).then(|| {
            format!(
                "the project simulation resolution is {mm} mm, coarser than the {required} mm \
                 the rest this project machines needs (the rest tool's TIP radius / 5). At that \
                 cell size the simulated stock cannot resolve what the coarse tool left. Set \
                 the resolution to {required} mm or finer, or to auto."
            )
        })
    }

    /// The door of `Command::SetSimulationResolution`.
    ///
    /// A new value drops the simulation: its evidence is at a cell the
    /// project no longer names. The rest results at the old cell drop in
    /// the sweep `try_with_effects` runs after this.
    pub(crate) fn set_simulation_resolution_impl(
        &mut self,
        resolution: SimulationResolution,
    ) -> Result<(), crate::session::SessionError> {
        if let SimulationResolution::Fixed(mm) = resolution
            && !(mm.is_finite() && mm > 0.0)
        {
            return Err(crate::session::SessionError::InvalidParam(format!(
                "simulation resolution {mm} is not a positive cell size in mm"
            )));
        }
        if self.simulation_resolution == resolution {
            return Ok(());
        }
        let before = self.simulation_resolution_mm();
        self.simulation_resolution = resolution;
        if self.simulation_resolution_mm().to_bits() != before.to_bits() {
            self.drop_simulation(crate::session::SimulationDropCause::Resolution);
        }
        Ok(())
    }
}

/// The miss for a stock change of `setup` that moved.
fn stock_change_moved(
    setup: &crate::session::SetupData,
    id: crate::ids::StockChangeId,
    change: Option<&crate::compute::stock_change::StockChange>,
) -> SnapshotMiss {
    let name = change
        .map(|c| c.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("#{}", id.raw()));
    SnapshotMiss::StockChangeMoved {
        setup: setup.name.clone(),
        change: name,
    }
}

#[cfg(test)]
mod tests {
    use super::{RESOLUTION_FLOOR_MM, TOOL_RULE_CEILING_MM, auto_tool_rule_for_radius};
    use crate::geo::{BoundingBox3, P3};

    /// `ProjectSession::auto_tool_rule_mm` before B2, with its literal 8 M.
    fn legacy_session_rule(min_radius: f64, bbox: &BoundingBox3) -> f64 {
        let from_tool = if min_radius.is_finite() {
            (min_radius / 5.0).clamp(RESOLUTION_FLOOR_MM, TOOL_RULE_CEILING_MM)
        } else {
            TOOL_RULE_CEILING_MM
        };
        let sx = bbox.max.x - bbox.min.x;
        let sy = bbox.max.y - bbox.min.y;
        let from_grid = ((sx * sy) / 8_000_000.0).sqrt().max(RESOLUTION_FLOOR_MM);
        from_tool.max(from_grid)
    }

    /// `session::compute::auto_resolution_for_groups` before B2.
    fn legacy_groups_rule(min_radius: f64, bbox: &BoundingBox3) -> f64 {
        let from_tool = (min_radius / 5.0).clamp(0.02, 0.5);
        let max_cells: f64 = 8_000_000.0;
        let sx = bbox.max.x - bbox.min.x;
        let sy = bbox.max.y - bbox.min.y;
        let from_grid = ((sx * sy) / max_cells).sqrt().max(0.02);
        from_tool.max(from_grid)
    }

    #[test]
    fn the_one_auto_rule_gives_both_legacy_cells_bit_for_bit() {
        let footprints = [
            (100.0, 100.0),
            (380.0, 510.0),
            (1220.0, 2440.0),
            (5000.0, 5000.0),
            (0.0, 0.0),
        ];
        let radii = [0.05, 0.1, 0.5, 1.5, 3.175, 6.0, 12.7, f64::INFINITY];
        for (w, d) in footprints {
            let bbox = BoundingBox3 {
                min: P3::new(-10.0, -20.0, -30.0),
                max: P3::new(-10.0 + w, -20.0 + d, 0.0),
            };
            for r in radii {
                let now = auto_tool_rule_for_radius(r, &bbox);
                assert_eq!(
                    now.to_bits(),
                    legacy_session_rule(r, &bbox).to_bits(),
                    "session rule r={r} {w}x{d}"
                );
                assert_eq!(
                    now.to_bits(),
                    legacy_groups_rule(r, &bbox).to_bits(),
                    "groups rule r={r} {w}x{d}"
                );
            }
        }
    }
}
