//! The memory need of a simulation and of a plan start (sim perf item C,
//! `planning/sim_perf_2026-12-09/CEILING_W3_W6_DESIGN.md` 5.2).
//!
//! Every surface reads the need here, so the GUI, MCP and the CLI build one
//! `SimulationNeed` for one project state. The decision itself is
//! [`crate::budget::estimate::admit`].
//!
//! Mesh on request: what the surface reads is part of the request. The GUI
//! and MCP read the display (`SimReadsKind::Viewer`); the CLI and the
//! session door do not (`SimReadsKind::Batch`). So one job gives a lower
//! number on the CLI, and the same request gives the same number on every
//! surface.

use crate::budget::estimate::{SimulationLoad, SimulationNeed, model_copy_bytes};
use crate::compute::simulate::SimReadsKind;
use crate::compute::stock_retention::{RetentionGroup, RetentionRow};
use crate::session::{ProjectSession, SessionError, SimulationOptions};

impl ProjectSession {
    /// The need of the run that [`Self::run_simulation`] makes with `opts`:
    /// [`SimulationNeed::of_request`] of the session request, which is
    /// `SimReads::Batch` (`build_sim_request`).
    ///
    /// # Errors
    /// A tool outside its domain (the request builder).
    pub fn simulation_need(
        &self,
        opts: &SimulationOptions,
    ) -> Result<SimulationNeed, SessionError> {
        let groups = self.simulation_groups(opts)?;
        let request = self.build_sim_request(
            groups,
            self.stock_bbox(),
            self.resolution_mm(opts.resolution),
            opts.use_predicted_feed_in_gates,
        );
        Ok(SimulationNeed::of_request(&request))
    }

    /// THE need of a plan start (moved from the GUI `plan_preflight_refusal`).
    ///
    /// A plan generates first and simulates later, so its moves are not
    /// known yet. The need is a lower bound of its largest simulation: every
    /// enabled operation in the setups `0..=last_setup`, the moves of the
    /// results that exist now, and no trace, at
    /// [`Self::simulation_resolution_mm`]. R1: the closing simulation of a
    /// plan stores a prefix snapshot (the GUI and the CLI), so the need
    /// books it (`SimulationLoad::prefix_snapshot`).
    ///
    /// The footprint reads the same boxes as [`SimulationNeed::of_request`]:
    /// the stock box and the local grid box of each setup with an enabled
    /// operation (`SetupEvalContext::sim_local_stock_bbox`). Before item C
    /// the GUI read the world box only, so a lateral or flipped setup whose
    /// grid has more cells was not counted.
    ///
    /// `reads` is the kind of the closing simulation of the surface: the
    /// GUI passes `Viewer`, the CLI passes `Batch` (mesh on request).
    ///
    /// Kept grids (stage 2): the held grids come from the one rule of the
    /// run ([`SimReadsKind::kept_grids`]) over one group per setup with an
    /// enabled operation, with the facts of
    /// [`Self::retention_reads`]. The snapshot slots are the further slots
    /// of the last such group, where the closing run stores its snapshot.
    /// A phantom slot is not known before the plan runs; the rule keeps it
    /// for a rest reader, which this booking already holds.
    ///
    /// Row 48: a `Viewer` plan books the moved copies of the models that
    /// its enabled operations cut (`Self::deviation_sources`).
    #[must_use]
    pub fn plan_simulation_need(&self, last_setup: usize, reads: SimReadsKind) -> SimulationNeed {
        let mut load = SimulationLoad {
            simulated_toolpaths: 0,
            setup_groups: 0,
            held_grids: 0,
            snapshot_grids: 0,
            moves: 0,
            trace_samples: 0,
            prefix_snapshot: false,
            display: reads,
            model_copy_bytes: 0,
        };
        let mut boxes = vec![self.stock_bbox()];
        let mut retention = Vec::new();
        let mut planned = Vec::new();
        for setup in self.setups.iter().take(last_setup.saturating_add(1)) {
            let mut rows = Vec::new();
            for &index in &setup.toolpath_indices {
                let Some(config) = self
                    .toolpath_configs
                    .get(index)
                    .filter(|config| config.enabled)
                else {
                    continue;
                };
                planned.push(config);
                let (reads_prior, reads_checkpoint) = Self::retention_reads(config);
                rows.push(RetentionRow {
                    tool_id: config.tool_id,
                    reads_prior,
                    reads_checkpoint,
                });
                load.simulated_toolpaths = load.simulated_toolpaths.saturating_add(1);
                let moves = self
                    .result_at(index)
                    .map_or(0, |result| result.toolpath().moves.len());
                load.moves = load
                    .moves
                    .saturating_add(u64::try_from(moves).unwrap_or(u64::MAX));
            }
            if !rows.is_empty() {
                load.setup_groups = load.setup_groups.saturating_add(1);
                let context = super::SetupEvalContext::build_for_setup(self, Some(setup));
                boxes.extend(context.sim_local_stock_bbox());
                retention.push(RetentionGroup {
                    rows,
                    phantom_at: None,
                });
            }
        }
        load.held_grids = reads.kept_grids(&retention, None).held_grids();
        load.snapshot_grids = reads
            .kept_grids(&retention, retention.len().checked_sub(1))
            .held_grids()
            .saturating_sub(load.held_grids);
        if reads.builds_display() {
            load.model_copy_bytes =
                model_copy_bytes(&self.stock_bbox(), &self.deviation_sources(planned));
        }
        SimulationNeed::over_largest(&boxes, self.simulation_resolution_mm(), load)
            .with_prefix_snapshot(true)
    }
}
