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

use crate::budget::estimate::{SimulationLoad, SimulationNeed};
use crate::compute::simulate::SimReadsKind;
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
    #[must_use]
    pub fn plan_simulation_need(&self, last_setup: usize, reads: SimReadsKind) -> SimulationNeed {
        let mut load = SimulationLoad {
            simulated_toolpaths: 0,
            setup_groups: 0,
            moves: 0,
            trace_samples: 0,
            prefix_snapshot: false,
            display: reads,
        };
        let mut boxes = vec![self.stock_bbox()];
        for setup in self.setups.iter().take(last_setup.saturating_add(1)) {
            let mut enabled_here = false;
            for &index in &setup.toolpath_indices {
                if !self
                    .toolpath_configs
                    .get(index)
                    .is_some_and(|config| config.enabled)
                {
                    continue;
                }
                enabled_here = true;
                load.simulated_toolpaths = load.simulated_toolpaths.saturating_add(1);
                let moves = self
                    .result_at(index)
                    .map_or(0, |result| result.toolpath().moves.len());
                load.moves = load
                    .moves
                    .saturating_add(u64::try_from(moves).unwrap_or(u64::MAX));
            }
            if enabled_here {
                load.setup_groups = load.setup_groups.saturating_add(1);
                let context = super::SetupEvalContext::build_for_setup(self, Some(setup));
                boxes.extend(context.sim_local_stock_bbox());
            }
        }
        SimulationNeed::over_largest(&boxes, self.simulation_resolution_mm(), load)
            .with_prefix_snapshot(true)
    }
}
