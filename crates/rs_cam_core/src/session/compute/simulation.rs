//! Simulation and feed modulation.
//!
//! Builds the simulation request, runs the tri-dexel simulation, and feeds the
//! resulting cut trace back into the toolpath as a feed modulation. Split out
//! of `session/compute.rs` (P4).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use tracing::instrument;

use crate::compute::sim_prefix::SimMemo;
use crate::compute::simulate::{
    SimGroupEntry, SimToolpathEntry, SimulationRequest, entry_metrics_not_applicable,
    entry_tool_fields, group_stock_cut_direction, run_simulation_memoized,
    viewer_frame_moves_models,
};
use crate::compute::tool_config::ToolConfig;
use crate::compute::transform::{FaceUp, ZRotation};
use crate::geo::BoundingBox3;
use crate::ids::ToolpathId;
use crate::maps::geom_cache::cached_transform;
use crate::mesh::TriangleMesh;
use crate::session::{ProjectSession, SessionError, SimulationOptions, ToolpathConfig};

use super::{FeedContext, SimRequestContext, build_sim_request, modulate_annotated_against_trace};

/// What one plan carve did ([`ProjectSession::carve_plan_stock`]).
pub struct PlanCarveReport {
    /// The consumer of the stock.
    pub upto: ToolpathId,
    /// The entries the carve stamped.
    pub entries_carved: usize,
    /// The entries the cache gave.
    pub entries_reused: usize,
    /// The stored stock (the same `Arc` the plan slot holds).
    pub stock: Arc<crate::dexel_stock::TriDexelStock>,
    /// The stored record.
    pub source: crate::compute::source_stock::SourceStock,
}

impl ProjectSession {
    /// Shared `SimulationRequest` assembly for [`run_simulation`](Self::run_simulation)
    /// and `simulate_candidate_isolated` (S.12 dedup).
    ///
    /// The session half is the two records the assembly reads. Everything
    /// else is the free `build_sim_request`, so the strategy
    /// advisor's candidate simulation builds its request holding no session.
    /// The request is `SimReads::Batch` (mesh on request) with the readers
    /// of [`Self::batch_readers`] (kept grids, stage 2).
    pub(super) fn build_sim_request(
        &self,
        groups: Vec<SimGroupEntry>,
        stock_bbox: BoundingBox3,
        resolution: f64,
        use_predicted_feed_in_gates: bool,
    ) -> SimulationRequest {
        build_sim_request(
            &SimRequestContext {
                machine: &self.machine,
                post: &self.post,
            },
            groups,
            stock_bbox,
            resolution,
            use_predicted_feed_in_gates,
            self.batch_readers(),
        )
    }

    /// Row 48: the mesh models that a viewer run compares with, in the
    /// world frame: the mesh that each of `run` cuts (`Self::toolpath_mesh`),
    /// one time each, in the order of first use. When no operation of the
    /// run cuts a mesh model, the first mesh model of the project.
    pub(super) fn deviation_sources<'a>(
        &self,
        run: impl IntoIterator<Item = &'a ToolpathConfig>,
    ) -> Vec<Arc<TriangleMesh>> {
        let mut sources: Vec<Arc<TriangleMesh>> = Vec::new();
        for config in run {
            // An operation whose surface model is gone refuses to generate,
            // so a run holds no such operation.
            if let Ok(Some(mesh)) = self.toolpath_mesh(config)
                && !sources.iter().any(|held| Arc::ptr_eq(held, &mesh))
            {
                sources.push(mesh);
            }
        }
        if sources.is_empty() {
            sources.extend(self.models.iter().find_map(|m| m.mesh.clone()));
        }
        sources
    }

    /// Row 48: the `deviation_models` of a [`SimReads::Viewer`] run over
    /// `groups` on `stock_bbox`: `Self::deviation_sources` of the
    /// operations of the groups, in the frame that the variant states. The
    /// geometry cache holds each moved copy, so a second run copies nothing.
    ///
    /// [`SimReads::Viewer`]: crate::compute::simulate::SimReads::Viewer
    #[must_use]
    pub fn viewer_deviation_models(
        &self,
        groups: &[SimGroupEntry],
        stock_bbox: &BoundingBox3,
    ) -> Vec<Arc<TriangleMesh>> {
        let run = groups
            .iter()
            .flat_map(|group| &group.toolpaths)
            .filter_map(|entry| self.toolpath_configs.iter().find(|c| c.id == entry.id));
        let mut models = self.deviation_sources(run);
        if viewer_frame_moves_models(stock_bbox) {
            let frame = self.setup_transform_info(FaceUp::Top, ZRotation::Deg0);
            for model in &mut models {
                *model = cached_transform(model, &frame);
            }
        }
        models
    }

    /// Run tri-dexel stock simulation over all computed toolpaths.
    ///
    /// Equivalent to [`Self::run_simulation_memoized`] with no memo. A caller
    /// that runs the fixpoint ladder — where round N+1 re-simulates round N's
    /// toolpaths plus one more — should pass a cache instead.
    ///
    /// `room` is the memory room of the calling process (sim perf item C):
    /// the run passes the one preflight, [`crate::budget::estimate::admit`],
    /// before it releases the old simulation.
    ///
    /// # Errors
    /// As [`Self::run_simulation_memoized`].
    #[instrument(skip(self, opts, room))]
    pub fn run_simulation(
        &mut self,
        opts: &SimulationOptions,
        cancel: &AtomicBool,
        room: &crate::budget::MemoryRoom,
    ) -> Result<&super::SimulationResult, SessionError> {
        self.run_simulation_memoized(opts, cancel, None, room)
    }

    /// The simulation groups of the project as it stands: one per setup
    /// that has a generated toolpath, a phantom prior-stock slot, or (S2) a
    /// stock change. The core half of the "one request, two builders" rule
    /// (`compute/CLAUDE.md`); the GUI controller builds the other.
    ///
    /// F029: refuses a tool outside its domain (both builders refuse it).
    pub(crate) fn simulation_groups(
        &self,
        opts: &SimulationOptions,
    ) -> Result<Vec<SimGroupEntry>, SessionError> {
        let mut groups = Vec::new();
        // H1: the shoe of every entry, from one shoe plan.
        let shoe_of = self.resolved_shoe_lookup();
        for setup in &self.setups {
            let direction = group_stock_cut_direction(setup.face_up);

            let mut entries = Vec::new();
            // F.4: track whether this group's first pending (enabled,
            // ungenerated) `FromRemainingStock` toolpath needs a phantom
            // `prior_stocks` snapshot. Visited for every toolpath config in
            // plan order — not just the ones that make it into `entries` —
            // so the scan sees the true "generated yet?" state regardless
            // of `skip_ids` below.
            let mut phantom_scan = crate::compute::simulate::PhantomPriorStockScan::default();
            for &tp_idx in &setup.toolpath_indices {
                let Some(tc) = self.toolpath_configs.get(tp_idx) else {
                    continue;
                };
                let result = self.results.get(&tp_idx);
                // G-RESTLEVELS: an operation that generated EMPTY is carved
                // with no change. It is an entry like any other, so it gets
                // its own `prior_stocks` snapshot (its input stock) and it
                // passes that stock on unchanged. It never takes the phantom
                // slot: before this, an empty rest op took the group's one
                // phantom, and every rest op after it was refused for want of
                // a snapshot. The GUI builder always admitted empty results;
                // the two builders now give the scan the same answer, "a
                // result exists" (G-STICKYEMPTY stays fixed: the empty op
                // keeps a snapshot).
                phantom_scan.visit(
                    entries.len(),
                    tc.enabled,
                    result.is_some(),
                    tc.id,
                    tc.stock_source,
                );
                if let Some(result) = result {
                    // A disabled operation keeps its result for a later
                    // re-enable, and cuts nothing. The GUI builder admits
                    // enabled rows only; this one did not, so the two
                    // simulations disagreed on a project with a disabled
                    // generated row (G-RESTRES parity).
                    if !tc.enabled || opts.skip_ids.contains(&tc.id) {
                        continue;
                    }

                    // A missing tool drops the entry, as in the GUI
                    // builder. A default tool would carve the wrong shape
                    // (P2.5). Generation refuses a missing tool by its id,
                    // and `remove_tool` refuses a tool in use, so no
                    // production result reaches this arm. R2: an op with no
                    // tool has no result (generation refuses it).
                    let Some(tool) = self.toolpath_tool(tc) else {
                        continue;
                    };
                    let (tool_def, flute_count, tool_summary) =
                        entry_tool_fields(tool).map_err(SessionError::out_of_domain(tool))?;

                    let metrics_not_applicable = entry_metrics_not_applicable(
                        result.is_drill_op(),
                        &result.annotated().toolpath,
                        &tc.operation,
                    );
                    entries.push(SimToolpathEntry {
                        head: crate::compute::simulate::entry_head_fit(
                            &self.machine.head,
                            shoe_of(tp_idx),
                        ),
                        id: tc.id,
                        name: tc.name.clone(),
                        annotated: Arc::clone(result.annotated()),
                        tool: tool_def,
                        tool_id: tool.id,
                        flute_count,
                        tool_summary,
                        semantic_trace: result.semantic_trace.clone(),
                        spindle_rpm: tc.operation.spindle_rpm(),
                        metrics_not_applicable,
                        drill_op: result.drill_op().cloned(),
                        operation_config_hash: crate::compute::simulate::hash_operation_config(
                            &tc.operation,
                        ),
                    });
                }
            }

            let phantom_prior_stock = phantom_scan.finish();
            // S2: the shared resolution of the setup's stock changes.
            let stock_changes = crate::compute::simulate::group_stock_changes(setup, &self.models);
            // F.4: a setup whose every toolpath is still ungenerated builds
            // an empty `entries` vec — but if the FIRST enabled config in
            // plan order is a pending `FromRemainingStock` op, the "stock
            // before it" is simply the setup's start stock — since S0 the
            // final stock of the Z-axis setup before it, carried into this
            // setup's frame (there are zero predecessors in this setup to
            // distrust), so the phantom is
            // still valid and the group must still be emitted (with an
            // empty `toolpaths` vec) to carry it.
            // S2: a setup with stock changes and no toolpath still emits a
            // group, so its changes reach the stock of the setups after it.
            if !entries.is_empty() || phantom_prior_stock.is_some() || !stock_changes.is_empty() {
                // Per-setup local stock bbox and transform info derived from
                // the shared SetupTransformInfo helper (Phase E/D dedup).
                //
                // F-024 (2026-05-25): the per-setup dexel grid MUST span the
                // same Z range as the toolpath the simulator will stamp into
                // it. The toolpath generator's auto-default `top_z` is `0.0`
                // (see `compute/config.rs` `HeightsConfig::resolve`), so the
                // toolpath emits cut moves at Z=[0, -depth] regardless of
                // setup orientation. For identity setups (`face_up=Top`,
                // `z_rotation=Deg0`) no transform is applied to the toolpath
                // before stamping, so the dexel grid must also be in world
                // frame (`stock.origin_z..stock.top_z()`). Using a
                // zero-rooted local bbox `(0..stock_z)` here placed the
                // cutter at world Z=-2 below every dexel ray, which clears
                // the full ray length and inflates `axial_engagement_mm` to
                // the full stock height. Falling through to `None` makes
                // `run_simulation` fall back to `request.stock_bbox` (world
                // frame) for the per-setup grid, matching the toolpath frame.
                //
                // Non-identity setups continue to use the zero-origin
                // effective bbox — that path's frame consistency (toolpath
                // emission, `local_to_global` transform shape) is outside
                // F-024's scope.
                //
                // F-030: drive these decisions from the shared
                // `SetupEvalContext`. `sim_local_stock_bbox()` returns
                // `None` for identity setups (F-024 invariant) and
                // `Some(local_stock_bbox)` paired with `local_to_global`
                // for non-identity setups.
                let setup_ctx = super::SetupEvalContext::build_for_setup(self, Some(setup));
                let local_stock_bbox = setup_ctx.sim_local_stock_bbox();
                let local_to_global = setup_ctx.local_to_global.clone();
                // K1: the sixth shared decision.
                let obstacles = crate::compute::simulate::group_obstacles(setup, &self.models);

                groups.push(SimGroupEntry {
                    toolpaths: entries,
                    direction,
                    local_stock_bbox,
                    local_to_global,
                    phantom_prior_stock,
                    stock_changes,
                    obstacles,
                });
            }
        }

        Ok(groups)
    }

    /// Run tri-dexel stock simulation, resuming from a cached prefix.
    ///
    /// CMP-23: the S5 prefix memo used to reach exactly one production
    /// caller, the GUI compute worker, because `run_simulation` offered no
    /// way to pass one. The CLI ran the same fixpoint ladder the memo was
    /// built for and paid the full replay every round.
    ///
    /// The CACHE IS THE CALLER'S. `ProjectSession` derives `Clone`, so a
    /// session-owned cache would be copied with every clone and the memo's soundness argument — one
    /// in-process, single-slot cache — would not survive. `SimulationOptions`
    /// stays lifetime-free for the same kind of reason: it has 188 use sites
    /// and is stored by value in several of them.
    ///
    /// `memo: None` is byte-identical to no memo at all.
    ///
    /// Sim perf item C: the run takes the memory preflight
    /// ([`crate::budget::estimate::admit`] over `room` and the need of the
    /// request) BEFORE it releases the old simulation. A refusal is
    /// [`SessionError::OverMemoryBudget`], and the old simulation stays. An
    /// admission at a display stride above 1 builds coarser display meshes
    /// only; the result states it (`display_degrade`).
    ///
    /// # Errors
    /// - [`SessionError::OverMemoryBudget`] when the preflight refuses;
    /// - a tool outside its domain (the request builder);
    /// - [`crate::compute::simulate::SimulationError`] from the run.
    #[instrument(skip(self, opts, memo, room))]
    pub fn run_simulation_memoized(
        &mut self,
        opts: &SimulationOptions,
        cancel: &AtomicBool,
        memo: Option<SimMemo<'_>>,
        room: &crate::budget::MemoryRoom,
    ) -> Result<&super::SimulationResult, SessionError> {
        let stock_bbox = self.stock_bbox();

        // Build simulation groups from setups
        let groups = self.simulation_groups(opts)?;

        // F020: the ONE resolution rule, `ProjectSession::resolution_mm`,
        // gives the cell. `Auto` takes the tool rule and the rest rule over
        // the whole project, as the stored value does.
        let resolution = self.resolution_mm(opts.resolution);

        // Mesh on request: the session door is a batch surface. The request
        // is `SimReads::Batch` (`build_sim_request`), so the run builds no
        // display mesh and no per-vertex deviations, and it needs no model.
        // F-034: opt-in kinematics-aware cycle time / F-035 predicted-feed
        // gates are threaded through as `opts.use_predicted_feed_in_gates`;
        // see `build_sim_request`'s doc comment for how this path's knobs
        // differ from `simulate_candidate_isolated`'s.
        let request = self.build_sim_request(
            groups,
            stock_bbox,
            resolution,
            opts.use_predicted_feed_in_gates,
        );

        // Sim perf item C: the one memory preflight, before the release. A
        // refusal changes nothing: the old simulation stays and no grid is
        // allocated. R1: a run that stores a prefix snapshot books it.
        let need = crate::budget::estimate::SimulationNeed::of_request(&request)
            .with_prefix_snapshot(memo.as_ref().is_some_and(|memo| memo.store));
        let admission = crate::budget::estimate::admit(room, &need).map_err(|refusal| {
            SessionError::OverMemoryBudget {
                job: crate::budget::estimate::PreflightJob::Simulation,
                refusal,
            }
        })?;

        // Memory finding 2026-11-23: release the old result before the heavy
        // run, so the run never holds two results. No step of this run reads
        // the old result: the request reads `self.results`, the S5 memo
        // keeps its own snapshot, and the modulation pass reads the new
        // trace. A refusal above keeps the old result; a failure below
        // leaves none.
        let free = self.release_simulation();
        let mut result = run_simulation_memoized(&request, admission, cancel, |_| {}, memo)?;

        // F-036b — adaptive feed modulation post-pass.
        //
        // After the simulator produces the per-sample engagement
        // record, walk it once per cutting toolpath, aggregate samples
        // into a `Vec<PerMoveEngagement>` keyed by `move_index`, look
        // up the vendor LUT's chipload band, and call
        // [`crate::dressup::feed_modulation::adaptive_feed_modulate`] on a
        // mutable clone of the toolpath. The modulated toolpath replaces
        // the cached `Arc<AnnotatedToolpath>` in `self.results` so the
        // downstream G-code emitter
        // (`crate::gcode::emit_gcode` via `export_gcode_checked`) picks
        // up the per-move modulated feeds and emits per-move F-words —
        // F-036a's emitter contract.
        //
        // Inert when:
        //  - `opts.adaptive_feed_modulation == false` — which is NOT the
        //    default. `impl Default for SimulationOptions`
        //    (`session/mod.rs:878`) sets it `true` (Checkpoint J-3,
        //    2026-08-13, operator-binding; it was `false` before that).
        //    So on the default sim path this post-pass RUNS: it re-solves
        //    per-move feeds from the measured engagement and swaps the
        //    modulated toolpath into `self.results`, which is what the
        //    G-code emitter reads. Consequence a reader must not miss —
        //    a change to the engagement instrument changes emitted
        //    F-words, not just reported numbers. Callers that need the
        //    unmodulated IR (measurement harnesses, byte-identity A/Bs)
        //    must pass `adaptive_feed_modulation: false` explicitly.
        //    Measured and written up in
        //    `planning/perf_review_2026-08-19/DELTA_w5b_f3_corpus.md`
        //    §5.c / §6.
        //  - The vendor LUT has no `chip_load_min_mm` /
        //    `chip_load_max_mm` row for the active
        //    `(tool family, material, op family, pass role, diameter)`
        //    tuple — modulator gets no `ChiploadBand`. Since 2026-09-19
        //    (wanaka200 IMPLEMENTATION_PLAN work item A) such a
        //    toolpath modulates BANDLESS instead of being skipped: no
        //    chipload targeting, but the machine cutting ceiling and the
        //    geometric plunge guard still bind, so a bandless descent
        //    cannot exceed its operation's plunge rate.
        //
        // Modulation no longer requires an explicit machine `kinematics`
        // block — it falls back to `effective_kinematics` (the generic
        // wood-router profile), matching the strategy advisor. The GUI/MCP
        // sim path applies the same pass inside `Command::AdoptSimulation`
        // (F115). N7 (2026-09-11): the pass's cycle-time re-integration DOES
        // require that block, so with `kinematics: None` the feeds move and
        // the published runtimes do not.
        let _modulated = self.modulate_simulation_trace(&mut result.cut_trace, opts);

        self.store_simulation(free, result);
        #[expect(clippy::unwrap_used, reason = "we just assigned Some")]
        Ok(self.simulation.as_deref().unwrap())
    }

    /// P2: a plan step. Carve the prior stock of `upto` and store it in the
    /// plan slot of the session (`Command::AdoptPlanStock`).
    ///
    /// The request is the simulation's (`simulation_groups`, the cell rule
    /// `resolution_mm`, `SimReads::Batch`). The carve is
    /// [`crate::compute::plan_carve::carve_prior_stock`]: the stock only,
    /// with no trace, checkpoint, mesh, deviation, playback stock or feed
    /// modulation. It does not release or store the simulation, so
    /// [`Self::simulation_result`], the simulation epoch and the run counter
    /// stay as they were (constraint 3). The cache is the caller's, as for
    /// [`Self::run_simulation_memoized`].
    ///
    /// Sim perf item C: the carve takes the memory preflight over `room` and
    /// the need of the full run of its request, an upper bound of what a
    /// carve holds. So a carve is refused exactly when the closing run would
    /// be refused at every display stride.
    ///
    /// `Ok(None)`: the request holds no slot for `upto` (the phantom scan
    /// latched on an earlier operation with no result). Nothing is stored.
    ///
    /// # Errors
    /// - a tool outside its domain (the request builder);
    /// - [`crate::compute::simulate::SimulationError`] from the carve (an
    ///   obstacle that does not resolve, a stock change that cannot apply,
    ///   a cancel);
    /// - [`SessionError::StalePlanStock`] from the store;
    /// - [`SessionError::OverMemoryBudget`] when the preflight refuses.
    #[instrument(skip(self, opts, cancel, cache, room))]
    pub fn carve_plan_stock(
        &mut self,
        upto: ToolpathId,
        opts: &SimulationOptions,
        cancel: &AtomicBool,
        cache: &mut crate::compute::plan_carve::PlanStockCache,
        room: &crate::budget::MemoryRoom,
    ) -> Result<Option<PlanCarveReport>, SessionError> {
        let stock_bbox = self.stock_bbox();
        let groups = self.simulation_groups(opts)?;
        let resolution = self.resolution_mm(opts.resolution);
        let request = self.build_sim_request(
            groups,
            stock_bbox,
            resolution,
            opts.use_predicted_feed_in_gates,
        );
        let need = crate::budget::estimate::SimulationNeed::of_request(&request);
        let admission = crate::budget::estimate::admit(room, &need).map_err(|refusal| {
            SessionError::OverMemoryBudget {
                job: crate::budget::estimate::PreflightJob::PlanCarve,
                refusal,
            }
        })?;
        let carve = crate::compute::plan_carve::carve_prior_stock(
            &request, admission, upto, cache, cancel,
        )?;
        drop(request);
        let Some(carve) = carve else {
            return Ok(None);
        };
        let report = PlanCarveReport {
            upto: carve.upto,
            entries_carved: carve.entries_carved,
            entries_reused: carve.entries_reused,
            stock: Arc::clone(&carve.stock),
            source: carve.source.clone(),
        };
        let _ = self.apply(crate::session::Command::AdoptPlanStock(
            crate::session::AdoptPlanStockArgs {
                upto: carve.upto,
                stock: carve.stock,
                source: carve.source,
            },
        ))?;
        Ok(Some(report))
    }

    /// G-ROUGHCOV / G-THINSTAND: the coverage reading of each enabled 3D
    /// Rough (`OperationConfig::Adaptive3d`) in the stored simulation, read
    /// on the op's own checkpoint stock against the op's own target
    /// ([`crate::stock::standing_islands::measure_rough_coverage`]).
    ///
    /// The simulation triage entry points call this and hand the result to
    /// `SimulationTriage::build_with_rest_context`, so `run_simulation` and
    /// `get_diagnostics` publish it.
    ///
    /// # Which run (G-ROUGHCOV A2)
    ///
    /// The session answers for its stored run alone: the same toolpaths in
    /// the same move ranges as the evidence. An adopted run (the GUI) keeps
    /// no checkpoint (W2-E), so `Command::AdoptSimulation` reads the coverage
    /// at the store and keeps the readings with the run
    /// (`StoredSimulation`). A core run (CLI, tests) keeps its checkpoints,
    /// and this reads them. Every enabled 3D Rough in the evidence's run
    /// gets a reading: measured, or an abstention with its reason
    /// (`NoCheckpoint`, `RunNotStored`, …). The list is never empty for a
    /// run that holds a 3D Rough.
    ///
    /// # The target and the reach
    ///
    /// From the op's generation inputs (`resolve_generation_inputs`, the
    /// one producer): its mesh and spatial index, its cutter (the tool
    /// definition the planner's heightmap reads), its tool-centre boundary
    /// polygons (`boundary_centre`, the polygons the boundary clip keeps the
    /// tool centre in), a pinned `bottom_z` and the op's
    /// `stock_to_leave_axial` (its only leave dial,
    /// `adaptive3d_effective_stock_to_leave`). The measure builds the plan's
    /// reachable floor from them (A3).
    ///
    /// # Abstentions
    ///
    /// * A setup that is not the identity setup (its checkpoint carries a
    ///   `mesh_frame`): the checkpoint stock is setup-local, and this pass
    ///   reads the identity frame only (F-024: an identity group's grid is
    ///   in the world frame, the frame of the generation inputs).
    /// * No mesh, or inputs that do not resolve.
    /// * No checkpoint for the op, or a run the session does not hold.
    /// * A cell coarser than the stock to leave (in the measure).
    pub(crate) fn rough_coverage_readings(
        &self,
        evidence: &crate::session::ProjectEvidence<'_>,
    ) -> Vec<crate::stock::standing_islands::RoughCoverageReading> {
        self.rough_coverage_where(evidence, None)
    }

    /// The coverage reading of ONE toolpath, by id: the door
    /// `narrate_toolpath` reads (lead ruling 2026-10-23). `None` when the
    /// toolpath is not an enabled 3D Rough in the evidence's run. Same
    /// rules as [`Self::rough_coverage_readings`].
    pub fn rough_coverage_reading(
        &self,
        toolpath_id: ToolpathId,
        evidence: &crate::session::ProjectEvidence<'_>,
    ) -> Option<crate::stock::standing_islands::RoughCoverageReading> {
        self.rough_coverage_where(evidence, Some(toolpath_id))
            .into_iter()
            .next()
    }

    /// G-ROUGHCOV A2: the readings of the evidence's run, for every
    /// enabled 3D Rough in it (or only `only`).
    ///
    /// 1. The session holds the evidence's run, and the adopt read its
    ///    coverage: those readings.
    /// 2. The session holds the evidence's run: computed from its
    ///    checkpoints ([`Self::rough_coverage_for_run`]).
    /// 3. Otherwise: a `RunNotStored` abstention per rough. An enabled 3D
    ///    Rough in the run never reads as an empty list.
    fn rough_coverage_where(
        &self,
        evidence: &crate::session::ProjectEvidence<'_>,
        only: Option<ToolpathId>,
    ) -> Vec<crate::stock::standing_islands::RoughCoverageReading> {
        use crate::stock::standing_islands::{
            RoughCoverageAbstention, RoughCoverageOutcome, RoughCoverageReading,
        };
        let wanted = |id: ToolpathId| only.is_none_or(|o| o == id);
        let ids: Vec<ToolpathId> = evidence.boundaries.iter().map(|b| b.0).collect();
        if let Some(sim) = self.simulation.as_ref()
            && self.stored_run_is(evidence)
        {
            if let Some(read) = sim.rough_coverage() {
                return read
                    .iter()
                    .filter(|r| wanted(r.toolpath_id))
                    .cloned()
                    .collect();
            }
            let checkpoints: Vec<&crate::compute::simulate::SimCheckpointMesh> =
                sim.checkpoints.iter().map(|c| &**c).collect();
            return self
                .rough_coverage_for_run(&ids, &checkpoints)
                .into_iter()
                .filter(|r| wanted(r.toolpath_id))
                .collect();
        }
        self.toolpath_configs
            .iter()
            .filter(|tc| Self::is_coverage_rough(tc) && ids.contains(&tc.id) && wanted(tc.id))
            .map(|tc| RoughCoverageReading {
                toolpath_id: tc.id,
                outcome: RoughCoverageOutcome::NotMeasurable(RoughCoverageAbstention::RunNotStored),
            })
            .collect()
    }

    /// The coverage readings of one run, from its checkpoints: one reading
    /// per enabled 3D Rough whose id is in `boundary_ids` (`boundary_ids[i]`
    /// is the toolpath of boundary `i`; a checkpoint names its boundary by
    /// `boundary_index`). A rough with no checkpoint reads `NoCheckpoint`.
    ///
    /// `Command::AdoptSimulation` calls this one time per run with the
    /// checkpoints of the caller, which the session does not keep (W2-E),
    /// and keeps the readings.
    ///
    /// Cost: per rough, one generation-input resolve and one
    /// `surface_z_at` per grid column of its stock.
    pub(crate) fn rough_coverage_for_run(
        &self,
        boundary_ids: &[ToolpathId],
        checkpoints: &[&crate::compute::simulate::SimCheckpointMesh],
    ) -> Vec<crate::stock::standing_islands::RoughCoverageReading> {
        self.toolpath_configs
            .iter()
            .enumerate()
            .filter(|(_, tc)| Self::is_coverage_rough(tc) && boundary_ids.contains(&tc.id))
            .map(|(index, tc)| {
                let checkpoint = checkpoints
                    .iter()
                    .copied()
                    .find(|c| boundary_ids.get(c.boundary_index) == Some(&tc.id));
                self.rough_coverage_at(index, tc, checkpoint)
            })
            .collect()
    }

    /// An enabled 3D Rough: the ops the coverage reading covers.
    /// Kept grids (stage 2): THE readers of the stocks of a batch run. One
    /// fact per toolpath ([`Self::retention_reads`]) feeds both the run
    /// ([`Self::build_sim_request`]) and the preflight
    /// ([`Self::plan_simulation_need`]).
    pub(crate) fn batch_readers(&self) -> crate::compute::simulate::BatchReaders {
        let mut readers = crate::compute::simulate::BatchReaders::none();
        for tc in &self.toolpath_configs {
            let (prior, checkpoint) = Self::retention_reads(tc);
            if prior {
                let _ = readers.prior.insert(tc.id);
            }
            if checkpoint {
                let _ = readers.checkpoint.insert(tc.id);
            }
        }
        readers
    }

    /// The stocks a session reader reads of the toolpath `tc` after a batch
    /// run: (the prior stock, the checkpoint stock).
    ///
    /// - The prior stock: a rest operation (`StockSource::reads_machined_stock`)
    ///   reads it for its plan carve, its generation and its findings.
    /// - The checkpoint stock: the rough coverage of a 3D Rough
    ///   ([`Self::is_coverage_rough`]) reads the stock after it.
    ///
    /// The run book and the group tail need no fact here: the rule keeps
    /// each segment end and each tail by the request alone.
    pub(crate) fn retention_reads(tc: &crate::session::ToolpathConfig) -> (bool, bool) {
        (
            tc.stock_source.reads_machined_stock(),
            Self::is_coverage_rough(tc),
        )
    }

    fn is_coverage_rough(tc: &crate::session::ToolpathConfig) -> bool {
        tc.enabled
            && matches!(
                tc.operation,
                crate::compute::catalog::OperationConfig::Adaptive3d(_)
            )
    }

    /// True when `self.simulation` is the run of `evidence`: the same
    /// toolpaths in the same move ranges.
    fn stored_run_is(&self, evidence: &crate::session::ProjectEvidence<'_>) -> bool {
        let Some(sim) = self.simulation.as_ref() else {
            return false;
        };
        sim.boundaries.len() == evidence.boundaries.len()
            && sim
                .boundaries
                .iter()
                .zip(&evidence.boundaries)
                .all(|(b, &(id, start, end))| {
                    b.id == id && b.start_move == start && b.end_move == end
                })
    }

    /// The reading of the 3D Rough at `index` on `checkpoint`, the stock
    /// after it. `None` checkpoint: `NoCheckpoint`.
    fn rough_coverage_at(
        &self,
        index: usize,
        tc: &crate::session::ToolpathConfig,
        checkpoint: Option<&crate::compute::simulate::SimCheckpointMesh>,
    ) -> crate::stock::standing_islands::RoughCoverageReading {
        use crate::stock::standing_islands::{
            RoughCoverageAbstention, RoughCoverageOutcome, RoughCoverageReading, RoughTarget,
            measure_rough_coverage,
        };

        let not_measurable = RoughCoverageOutcome::NotMeasurable;
        // Kept grids (stage 2): a batch run keeps the stock after each
        // coverage rough (`ProjectSession::batch_readers`). A dropped stock
        // reads as no checkpoint.
        let checkpoint = checkpoint
            .and_then(|checkpoint| checkpoint.stock.held().map(|stock| (checkpoint, stock)));
        let outcome = match (&tc.operation, checkpoint) {
            (
                crate::compute::catalog::OperationConfig::Adaptive3d(cfg),
                Some((checkpoint, stock)),
            ) => {
                if checkpoint.mesh_frame.is_some() {
                    not_measurable(RoughCoverageAbstention::SetupNotIdentity)
                } else {
                    match self.resolve_generation_inputs(index, &AtomicBool::new(false)) {
                        Err(e) => not_measurable(RoughCoverageAbstention::TargetUnresolved {
                            error: e.to_string(),
                        }),
                        Ok(inputs) => match (inputs.mesh.as_deref(), inputs.spatial_index()) {
                            (Some(mesh), Some(spatial)) => {
                                let centre = inputs.boundary_centre();
                                let target = RoughTarget {
                                    mesh,
                                    index: spatial,
                                    cutter: &inputs.tool_def,
                                    stock_to_leave_mm: cfg.stock_to_leave_axial,
                                    pinned_floor_z: inputs
                                        .heights
                                        .bottom_pinned
                                        .then_some(inputs.heights.bottom_z),
                                    centre: centre.as_deref(),
                                };
                                measure_rough_coverage(stock, &target)
                            }
                            _ => not_measurable(RoughCoverageAbstention::NoModel),
                        },
                    }
                }
            }
            _ => not_measurable(RoughCoverageAbstention::NoCheckpoint),
        };
        RoughCoverageReading {
            toolpath_id: tc.id,
            outcome,
        }
    }

    /// Modulate ONE toolpath's per-move feeds against a simulation cut
    /// trace, reading the material, the machine and the default spindle
    /// speed off the session.
    ///
    /// The session door onto the free `modulate_annotated_against_trace`,
    /// which holds the body. The strategy advisor takes that
    /// function directly with the records its handle captured.
    #[expect(
        clippy::too_many_arguments,
        reason = "each parameter is a separate input that the callers supply"
    )]
    fn modulate_annotated_against_trace(
        &self,
        annotated: &crate::trace::toolpath_spans::AnnotatedToolpath,
        operation: &crate::compute::OperationConfig,
        tool_cfg: &ToolConfig,
        toolpath_id: ToolpathId,
        cut_trace: &crate::stock::simulation_cut::SimulationCutTrace,
        band: Option<crate::dressup::feed_modulation::ChiploadBand>,
        kinematics: crate::machine::kinematics::MachineKinematics,
        max_feed: crate::machine::CuttingCeilingMmMin,
        rapid_feed: f64,
        strategy: crate::dressup::feed_modulation::ModulationStrategy,
        mode: crate::dressup::feed_modulation::ModulationMode,
        feed_scale: f64,
    ) -> Option<(
        crate::toolpath::Toolpath,
        crate::dressup::feed_modulation::ModulationOutcome,
    )> {
        modulate_annotated_against_trace(
            &FeedContext {
                material: &self.stock.material,
                machine: &self.machine,
                default_spindle_rpm: self.post.spindle_speed,
            },
            annotated,
            operation,
            tool_cfg,
            toolpath_id,
            cut_trace,
            band,
            kinematics,
            max_feed,
            rapid_feed,
            strategy,
            mode,
            feed_scale,
        )
    }

    /// F-039 — apply the adaptive feed-modulation post-pass to an
    /// already-computed simulation cut trace
    /// (`planning/UNIFIED_LOAD_MODEL_2026-06-18.md` §10.6). It writes the
    /// modulated toolpaths into `self.results` (so G-code export carries
    /// the optimized per-move feeds) and stamps `modulation_summaries` and
    /// the re-timed runtimes onto the trace in place. Gated on
    /// `opts.adaptive_feed_modulation`; otherwise a no-op (the
    /// byte-identical baseline).
    ///
    /// F115: crate-private. It writes `self.results`, so it runs only
    /// inside a door: `run_simulation` and `Command::AdoptSimulation`
    /// (the GUI and MCP path). It returns every toolpath index whose
    /// result it rewrote.
    pub(crate) fn modulate_simulation_trace(
        &mut self,
        cut_trace: &mut Option<Arc<crate::stock::simulation_cut::SimulationCutTrace>>,
        opts: &super::SimulationOptions,
    ) -> std::collections::BTreeSet<usize> {
        // Operator rulings 2026-11-15: the feed modulation switch of the
        // project gates every door (`run_simulation`, `AdoptSimulation`),
        // and states the mode of the run (P32: cap only or full).
        let Some(mode) = self.feed_modulation.mode() else {
            return std::collections::BTreeSet::new();
        };
        if !opts.adaptive_feed_modulation {
            return std::collections::BTreeSet::new();
        }
        self.apply_adaptive_feed_modulation(cut_trace, opts, mode)
    }

    /// N2 — integrate ONE toolpath's stored motion on the caller's clock.
    ///
    /// The modulation re-time uses this to rebuild every runtime the
    /// integrator published, drills included. It reads `self.results`, so it
    /// sees the modulated IR the re-time already swapped in.
    ///
    /// Returns `None` when the toolpath has no config or no cached result.
    /// `None` means NOT INTEGRATED here; the caller decides what to keep.
    fn reintegrate_toolpath(
        &self,
        toolpath_id: ToolpathId,
        kinematics: &crate::machine::kinematics::MachineKinematics,
        max_feed: f64,
        rapid_feed: f64,
    ) -> Option<crate::machine::kinematics::CycleTimeBreakdown> {
        let (idx, _) = self
            .toolpath_configs
            .iter()
            .enumerate()
            .find(|(_, tc)| tc.id == toolpath_id)?;
        let result_slot = self.results.get(&idx)?;
        Some(crate::machine::kinematics::compute_cycle_time_breakdown(
            &result_slot.annotated().toolpath,
            kinematics,
            max_feed,
            rapid_feed,
        ))
    }

    /// F-036b — apply the per-move adaptive feed modulator to every
    /// computed toolpath after `run_simulation` produces its trace.
    ///
    /// Walks each toolpath's `SimulationCutSample`s, aggregates them
    /// time-weighted into a `Vec<PerMoveEngagement>` keyed by
    /// `move_index`, looks up the vendor LUT chipload band, builds the
    /// `ModulationContext`, and calls
    /// [`crate::dressup::feed_modulation::adaptive_feed_modulate`] on a `clone`
    /// of the cached `Arc<AnnotatedToolpath>::toolpath`. When the
    /// modulator reports any feed change, the `Arc<AnnotatedToolpath>`
    /// in `self.results` is swapped for a new one wrapping the modulated
    /// toolpath — `Arc::make_mut` is not used because the trace
    /// `samples` still hold the legacy `Arc` and we want them to remain
    /// pinned to the pre-modulation IR for diagnostic continuity.
    ///
    /// No-op (silently) when:
    ///  - The simulation produced no `cut_trace`.
    ///  - A toolpath has no cut samples (drill-only / all-rapid / etc.).
    ///  - The modulator returns
    ///    `ModulationError::EngagementLengthMismatch` (defensive — only
    ///    fires when the toolpath has been re-generated between sim and
    ///    modulation; impossible inside `run_simulation`'s single
    ///    transaction).
    ///
    /// A toolpath with no vendor chipload row modulates BANDLESS
    /// (machine ceiling + geometric plunge guard) rather than being
    /// skipped — wanaka200 IMPLEMENTATION_PLAN work item A, 2026-09-19.
    ///
    /// The chipload band source is
    /// [`crate::tool_load::modulation_bands_for_session`]. It reads the
    /// same per-toolpath resolver as the chipload viewport coloring and
    /// the timeline envelope readout, so band semantics match the rest of
    /// the load-gates surface. A2 (point mode): a row that prints one
    /// value gives a point, and the modulator caps the toolpath at the
    /// point with no floor. The viewport map stays band-only.
    fn apply_adaptive_feed_modulation(
        &mut self,
        cut_trace: &mut Option<Arc<crate::stock::simulation_cut::SimulationCutTrace>>,
        opts: &super::SimulationOptions,
        mode: crate::dressup::feed_modulation::ModulationMode,
    ) -> std::collections::BTreeSet<usize> {
        // F115: every index whose result slot the loop below rewrites.
        let mut rewritten = std::collections::BTreeSet::new();
        // Engagement aggregation + `ModulationContext` build now live in the
        // shared `modulate_annotated_against_trace`; this pass only needs the
        // chipload band (or point, A2) of each toolpath.
        let Some(cut_trace_ref) = cut_trace.as_deref() else {
            return rewritten;
        };
        // Modulation runs against the machine's effective kinematics — the
        // generic-wood-router fallback when no explicit block is set — so it
        // applies on every machine, matching the strategy advisor (step 5).
        let kinematics = self.machine.effective_kinematics();
        let bands = crate::tool_load::modulation_bands_for_session(self, Some(cut_trace_ref));
        // No `bands.is_empty()` early return: a session with NO
        // banded toolpath still bandless-modulates every candidate
        // (machine ceiling + geometric plunge guard).

        // F-039 — accumulator for the per-(toolpath_id, move_index)
        // `(feed, binding)` map and the per-toolpath
        // `ModulationSummary`. Stamped onto the cut trace below.
        let mut modulated_feeds: std::collections::BTreeMap<
            (ToolpathId, usize),
            (f64, crate::tool_load::BindingConstraint),
        > = std::collections::BTreeMap::new();
        let mut modulation_summaries: std::collections::BTreeMap<
            ToolpathId,
            crate::tool_load::ModulationSummary,
        > = std::collections::BTreeMap::new();

        // F4: modulation raises/lowers CUTTING feed — its ceiling is
        // the cutting ceiling. Rapids keep the travel rate.
        // F002: the typed ceiling; the modulator takes no bare travel rate.
        let max_feed = self.machine.cutting_ceiling().at_least(1.0);
        let rapid_feed = self.post.rapid_feed_mm_min(&self.machine);

        // Toolpath indices to walk: enabled, with a result, with at least
        // one sample in the trace. P32: the run modulates the DRESSED path
        // of a result, so a toolpath that this simulation did not run (a
        // skipped id, a toolpath outside a prefix run) must stay out: with
        // no sample every move reads "no engagement", and the pass would
        // write the dressed feeds over the feeds of the run that did
        // simulate it.
        let simulated: std::collections::HashSet<ToolpathId> = cut_trace_ref
            .samples
            .iter()
            .map(|s| s.toolpath_id)
            .collect();
        let candidate_indices: Vec<(usize, ToolpathId)> = self
            .toolpath_configs
            .iter()
            .enumerate()
            .filter(|(idx, tc)| {
                tc.enabled && self.results.contains_key(idx) && simulated.contains(&tc.id)
            })
            .map(|(idx, tc)| (idx, tc.id))
            .collect();

        // W2.5 (D10): every caller stores this run next, so the rewritten
        // results name the run number that store gives it. B5: each tag
        // also records the stock the simulation carved before its
        // toolpath. The records are built before the loop swaps a slot.
        let simulation_run = self.next_simulation_run();
        let mut sources = self.carved_sources(
            &candidate_indices
                .iter()
                .map(|&(_, id)| id)
                .collect::<std::collections::HashSet<_>>(),
            &opts.skip_ids,
        );
        for (idx, toolpath_id) in candidate_indices {
            // Banded: the vendor envelope. Point (A2): the printed value,
            // a cap with no floor. Bandless (no row, or values that fail
            // `ChiploadBand::new` / `ChiploadBand::point`): `None` —
            // previously this arm `continue`d, which made the geometric
            // plunge guard unreachable for bandless ops (the wanaka200
            // V-bit ProjectCurve emitted a 1165 mm/min vertical descent
            // against its own 400 mm/min plunge rate).
            let band = bands.get(&toolpath_id).copied();
            let Some(tc) = self.toolpath_configs.get(idx) else {
                continue;
            };
            let Some(tool_cfg) = self.toolpath_tool(tc) else {
                continue;
            };
            let Some(result) = self.results.get(&idx) else {
                continue;
            };
            // P32: the run modulates the DRESSED path of the result, also
            // when the slot holds the feeds of an earlier modulation. So
            // the feed of each input move is its dressed feed (cap only
            // emits no feed above it), and a run does not read the feeds
            // that another run wrote.
            let slot_arc = result.annotated();
            let dressed = match &result.provenance {
                crate::session::ResultProvenance::Dressed => {
                    crate::session::DressedPath::new(Arc::clone(slot_arc))
                }
                crate::session::ResultProvenance::Modulated { dressed, .. } => dressed.clone(),
            };
            let annotated_arc = dressed.path();
            // S11: an op with no feed has no commanded feed to modulate.
            let Some(commanded_feed_for_summary) = tc.operation.feed_rate() else {
                continue;
            };
            // G-FEEDMAX: the op's `feed_max_rate` caps every feed stage,
            // so it caps the modulator next to the machine ceiling. P20e:
            // THE op ceiling, the one the gate reference reads
            // (`MachineProfile::op_steady_feed`).
            let max_feed = self.machine.op_cutting_ceiling(tc.dressups.feed_max_rate);
            // F-039 core (shared with the strategy advisor): aggregate
            // engagement + build the deflection / power / chipload context
            // and modulate this toolpath's per-move feeds in one place.
            let Some((modulated_toolpath, outcome)) = self.modulate_annotated_against_trace(
                annotated_arc.as_ref(),
                &tc.operation,
                tool_cfg,
                toolpath_id,
                cut_trace_ref,
                band,
                kinematics,
                max_feed,
                rapid_feed,
                opts.modulation_strategy,
                mode,
                opts.modulation_feed_scale,
            ) else {
                continue;
            };
            // Stamp per-move map onto the trace-wide accumulator
            // (always — even if no feed actually changed, the
            // diagnostic surface uses this for the "all moves
            // visited" coverage signal).
            for (move_idx, value) in &outcome.per_move {
                modulated_feeds.insert((toolpath_id, *move_idx), *value);
            }
            if let Some(summary) = outcome.build_summary(
                commanded_feed_for_summary,
                opts.modulation_feed_scale,
                opts.modulation_strategy,
            ) {
                modulation_summaries.insert(toolpath_id, summary);
            }
            // P32: a result with no visited move (a drill cycle, a path
            // of skipped intents) is not modulated: it stays as it is.
            if outcome.per_move.is_empty() {
                continue;
            }
            // B5: a modulated slot that already holds exactly these feeds,
            // from a run with the same settings, keeps its path and its tag
            // (the run that wrote it, and the stock record of that run). A
            // generation plan simulates a prefix per rest operation; a later
            // run that gives an earlier toolpath the same feeds is not a new
            // modulation of it.
            //
            // P33 part C: the old tag stands only while its stock record is
            // current. When the record is not current (a toolpath that held
            // no result in that run now carves before this one), this run
            // simulated the toolpath on the stock as it stands and gave the
            // same feeds: it CONFIRMED them. The tag then takes this run
            // and its record. The path in the slot does not move, so the
            // toolpath is not in the rewritten set.
            if let crate::session::ResultProvenance::Modulated {
                source: slot_source,
                strategy,
                feed_scale,
                mode: slot_mode,
                held,
                ..
            } = &result.provenance
                && *strategy == opts.modulation_strategy
                && feed_scale.to_bits() == opts.modulation_feed_scale.to_bits()
                && *slot_mode == mode
                && *held == outcome.held
                && same_feeds(&slot_arc.toolpath, &modulated_toolpath)
            {
                if self.source_is_current(toolpath_id, slot_source).is_err() {
                    let confirmed = sources.remove(&toolpath_id).unwrap_or_default();
                    if let Some(crate::session::ResultProvenance::Modulated {
                        simulation_run: slot_run,
                        source: slot_source,
                        ..
                    }) = self.results.get_mut(&idx).map(|slot| &mut slot.provenance)
                    {
                        *slot_run = simulation_run;
                        *slot_source = confirmed;
                    }
                }
                continue;
            }
            // P32: a result that the modulator visited takes the modulated
            // tag, also when no feed changed (the common case in cap only:
            // an op inside every limit). Its rows then read the modulation
            // of this run, not "until modulated" with no end. With no
            // changed feed the slot holds the dressed path itself.
            let new_arc = if outcome.changed == 0 {
                Arc::clone(annotated_arc)
            } else {
                Arc::new(crate::trace::toolpath_spans::AnnotatedToolpath {
                    toolpath: modulated_toolpath,
                    spans: annotated_arc.spans.clone(),
                    spans_valid: annotated_arc.spans_valid,
                    // Modulation rewrites feeds, not geometry: the planner
                    // engagement samples stay valid by position, and the
                    // rest grid, rest regions and area regions are
                    // toolpath-wide metadata. Carry the side channel
                    // through unchanged.
                    produced: annotated_arc.produced.clone(),
                })
            };
            // F115: the slot is rewritten when it holds another path now.
            let slot_moves = !Arc::ptr_eq(&new_arc, slot_arc);
            // Rebuild the op_data variant with the swapped Arc.
            let new_op_data = match &result.op_data {
                crate::ops::drill_op::OpData::Toolpath(_) => {
                    crate::ops::drill_op::OpData::Toolpath(new_arc)
                }
                crate::ops::drill_op::OpData::DrillOp(drill, _) => {
                    crate::ops::drill_op::OpData::DrillOp(Arc::clone(drill), new_arc)
                }
            };
            let source = sources.remove(&toolpath_id).unwrap_or_default();
            if let Some(slot) = self.results.get_mut(&idx) {
                slot.op_data = new_op_data;
                slot.provenance = crate::session::ResultProvenance::Modulated {
                    simulation_run,
                    source,
                    strategy: opts.modulation_strategy,
                    feed_scale: opts.modulation_feed_scale,
                    dressed,
                    mode,
                    held: outcome.held,
                };
                if slot_moves {
                    let _ = rewritten.insert(idx);
                }
            }
        }
        // The swaps above give new `Arc`s with the same moves. Point every
        // record at them, so a read does not hash each frame.
        self.refresh_source_pointers();

        // F-036b1 sequencing fix: F-034's `apply_kinematics_cycle_time`
        // runs INSIDE `run_simulation` (before modulation), so the
        // trace's `total_runtime_s` reflects the pre-modulation
        // commanded feeds. After modulation rewrites per-move feeds,
        // re-walk every toolpath through `compute_cycle_time` and update
        // the trace's per-toolpath + project-total runtime so callers
        // (F-036c regression test, GUI panel, diagnostics summary) see
        // the modulated cycle time. N2 (2026-09-10) extends "every
        // toolpath" to mean it: read the ONE CLOCK note below.
        let Some(trace_arc) = cut_trace.as_mut() else {
            return rewritten;
        };
        let trace = Arc::make_mut(trace_arc);
        // N7 (2026-09-11, operator ruling) — the re-time integrates only when
        // the machine carries a kinematics block. `MachineProfile::kinematics`
        // is the F-034 feature flag: its `None` keeps the live-sim
        // `total_runtime_s` byte-identical, and every preset ships `None`.
        // `effective_kinematics()` below falls back to the generic wood
        // router, so without this guard an unconfigured machine got a full
        // re-integration whenever modulation ran — and `readiness.rs` then
        // labelled that guess `CycleTimeBasis::MachineModel`.
        //
        // The modulation of feeds above is NOT guarded. It still applies on
        // every machine. Only the cycle-time re-integration is skipped.
        //
        // The G-AIRDENOM rebase inside the loop is skipped with the block, on
        // purpose. `rebase_cutting_times` takes the integrator's own
        // `CycleTimeBreakdown` as the clock it moves the cutting seconds onto.
        // With no integration there is no such clock, so the naive dexel
        // seconds at the commanded feed stay the one time base. A rebase
        // against a fallback integration, with `total_runtime_s` left naive,
        // rebuilds the exact mixed-base defect G-AIRDENOM closed.
        //
        // Sentry: `tests/retime_respects_no_kinematics_n7.rs`.
        if self.machine.kinematics.is_some() {
            // N2 (2026-09-10) — ONE CLOCK for every runtime this pass publishes.
            // The re-time integrates on `effective_kinematics()` and the cutting
            // feed ceiling — the clock the EMITTED feeds run at. The integrator
            // inside `run_simulation` used the machine's own `kinematics` block
            // and `max_feed_mm_min`, so the two clocks can differ. After this pass
            // no published runtime carries the integrator's clock:
            // `toolpath_runtimes`, the engagement summaries and the project total
            // are re-integrated together and published together.
            //
            // The map covers every toolpath the integrator reached, DRILLS
            // INCLUDED. A drill has no engagement summary, so a fold over
            // `toolpath_summaries` alone drops its seconds. That is G-DRILLTIME,
            // and N2 is the same defect re-opened on this path.
            let mut per_toolpath_runtime: std::collections::BTreeMap<
                ToolpathId,
                crate::machine::kinematics::CycleTimeBreakdown,
            > = std::collections::BTreeMap::new();
            for entry in &trace.toolpath_runtimes {
                // A toolpath with no config or no cached result cannot be
                // re-integrated. Keep the integrator's own value rather than drop
                // the entry: dropping it is the exact shape of the defect above.
                let b = self
                    .reintegrate_toolpath(
                        entry.toolpath_id,
                        &kinematics,
                        max_feed.mm_min(),
                        rapid_feed,
                    )
                    .unwrap_or(entry.breakdown);
                per_toolpath_runtime.insert(entry.toolpath_id, b);
            }
            // G-AIRDENOM (2026-09-08) — the loop below rewrites
            // `total_runtime_s` onto the integrator's clock. The cutting
            // slices must move with it or the two air-cut percentages divide
            // one numerator by two different time models. Deltas are folded
            // into the project summary after the loop, the same way the project
            // total is, so a toolpath the loop skips keeps whatever the
            // accumulator gave it.
            let mut air_delta = 0.0;
            let mut cutting_delta = 0.0;
            let mut low_engagement_delta = 0.0;
            let mut rapid_delta = 0.0;
            // Disjoint field borrows: the loop takes `toolpath_summaries`
            // mutably while the rebase reads `samples`.
            let samples = &trace.samples;
            for tp_summary in &mut trace.toolpath_summaries {
                // Recompute the MoveIntent breakdown alongside the total —
                // leaving F-034's pre-modulation breakdown in place would
                // desynchronize `runtime_by_intent.total_s` from the
                // modulated `total_runtime_s` written below.
                let b = match per_toolpath_runtime.get(&tp_summary.toolpath_id) {
                    Some(&b) => b,
                    // N2 — the integrator published no runtime for this
                    // toolpath. Integrate here, exactly as this loop did
                    // before N2, and leave the empty slot empty.
                    //
                    // N7 — this arm no longer covers the no-kinematics case.
                    // That machine exits at the guard above, because a
                    // fallback integration is not a machine model. The arm
                    // stays defensive: it covers a summary the integrator
                    // itself did not reach on a machine that DOES carry a
                    // `kinematics` block.
                    None => {
                        let Some(b) = self.reintegrate_toolpath(
                            tp_summary.toolpath_id,
                            &kinematics,
                            max_feed.mm_min(),
                            rapid_feed,
                        ) else {
                            continue;
                        };
                        b
                    }
                };
                tp_summary.total_runtime_s = b.total_s;
                tp_summary.runtime_by_intent = Some(b);
                // G-AIRDENOM — rebase this toolpath's cutting seconds onto the
                // clock just written above. `None` means the toolpath carried
                // no cutting samples (drill-only, all-rapid); leave it alone
                // rather than writing a zero over a measured value.
                if let Some(rebased) = crate::stock::simulation_cut::rebase_cutting_times(
                    samples,
                    tp_summary.toolpath_id,
                    &modulated_feeds,
                    &b,
                ) {
                    cutting_delta += rebased.cutting_runtime_s - tp_summary.cutting_runtime_s;
                    air_delta += rebased.air_cut_time_s - tp_summary.air_cut_time_s;
                    low_engagement_delta +=
                        rebased.low_engagement_time_s - tp_summary.low_engagement_time_s;
                    rapid_delta += rebased.rapid_runtime_s - tp_summary.rapid_runtime_s;
                    tp_summary.cutting_runtime_s = rebased.cutting_runtime_s;
                    tp_summary.air_cut_time_s = rebased.air_cut_time_s;
                    tp_summary.low_engagement_time_s = rebased.low_engagement_time_s;
                    tp_summary.rapid_runtime_s = rebased.rapid_runtime_s;
                    // `average_mrr_mm3_s` is `removed_volume / cutting_runtime_s`,
                    // baked at build time. Leaving it would break an identity a
                    // reader can check from two published fields, so it moves to
                    // the wall clock with its own denominator.
                    if rebased.cutting_runtime_s > 1e-9 {
                        tp_summary.average_mrr_mm3_s =
                            tp_summary.total_removed_volume_est_mm3 / rebased.cutting_runtime_s;
                    }
                }
            }
            // N2 — publish `toolpath_runtimes`, the matching summaries and the
            // project total through the one tail the integrator also uses, so both
            // paths write the same three slots the same way.
            crate::stock::simulation_cut::publish_cycle_times(trace, &per_toolpath_runtime);
            trace.summary.cutting_runtime_s += cutting_delta;
            trace.summary.air_cut_time_s += air_delta;
            trace.summary.low_engagement_time_s += low_engagement_delta;
            trace.summary.rapid_runtime_s += rapid_delta;
            if trace.summary.cutting_runtime_s > 1e-9 {
                trace.summary.average_mrr_mm3_s =
                    trace.summary.total_removed_volume_est_mm3 / trace.summary.cutting_runtime_s;
            }
        }
        // F-039 — stamp the per-move binding map + per-toolpath
        // modulation summaries onto the trace. Both fields are
        // `#[serde(skip)]` so artifact round-tripping is unaffected;
        // the maps are re-derivable when modulation re-runs.
        trace.modulated_feeds = modulated_feeds;
        trace.modulation_summaries = modulation_summaries;
        // Make the load gates grade the MODULATED feed, not the pre-modulation
        // sample feed. The cut-trace samples carry the feed the sim ran at
        // (modulation is a post-pass), so without this the chipload / power /
        // deflection gates — which read `effective_feed_for_sample`, backed by
        // `predicted_feeds` — would report the *un-modulated* load: an under-fed
        // path reads chipload-low even though modulation raised it into band.
        // Stamping the per-move modulated feed into `predicted_feeds` closes
        // that gap, the gate↔modulation agreement the unified load model targets
        // (`planning/UNIFIED_LOAD_MODEL_2026-06-18.md` §7).
        for (&key, &(feed, _binding)) in &trace.modulated_feeds {
            trace.predicted_feeds.insert(key, feed);
        }
        // P20c: the gates grade the feed the machine REACHES. With the F-035
        // flag on and a kinematics block (the N7 rule above), each modulated
        // move takes the reached feed of the modulated toolpath on the re-time
        // clock (per-axis rate and accel, `predicted_feeds_for_toolpath`), not
        // its commanded feed. The stamp above wrote over the reached feed the
        // simulator stamped; this puts it back for the new commands.
        if opts.use_predicted_feed_in_gates && self.machine.kinematics.is_some() {
            let modulated_ids: std::collections::BTreeSet<ToolpathId> =
                trace.modulated_feeds.keys().map(|(id, _)| *id).collect();
            for id in modulated_ids {
                let Some(slot) = self
                    .toolpath_configs
                    .iter()
                    .position(|tc| tc.id == id)
                    .and_then(|idx| self.results.get(&idx))
                else {
                    continue;
                };
                let reached = crate::machine::kinematics::predicted_feeds_for_toolpath(
                    &slot.annotated().toolpath,
                    &kinematics,
                    max_feed.mm_min(),
                    rapid_feed,
                );
                for (move_idx, reached_feed) in reached {
                    if let Some(stamped) = trace.predicted_feeds.get_mut(&(id, move_idx))
                        && trace.modulated_feeds.contains_key(&(id, move_idx))
                    {
                        *stamped = stamped.min(reached_feed);
                    }
                }
            }
        }
        // Modulation rewrote per-move feeds, so each modulated toolpath now
        // hashes differently than the pre-modulation value captured in the
        // trace's provenance — which would make `Self::sim_trace_is_fresh` (and the
        // load report) read `StaleSimulation`, dropping the very
        // `modulation_summary` this pass just stamped. Refresh the provenance
        // toolpath hashes against the modulated IR so the trace stays FRESH
        // relative to the toolpaths it now describes. Only toolpaths the
        // trace already covers are touched (others aren't part of this sim).
        if let Some(provenance) = trace.provenance.as_mut() {
            for (idx, tc) in self.toolpath_configs.iter().enumerate() {
                if !provenance.toolpath_hashes.contains_key(&tc.id) {
                    continue;
                }
                if let Some(slot) = self.results.get(&idx) {
                    provenance.toolpath_hashes.insert(
                        tc.id,
                        crate::compute::simulate::hash_toolpath(&slot.annotated().toolpath),
                    );
                }
            }
        }
        rewritten
    }
}

/// `true` when `a` and `b` hold the same count of moves and each pair of
/// moves has the same feed (bit for bit; a rapid pairs with a rapid).
fn same_feeds(a: &crate::toolpath::Toolpath, b: &crate::toolpath::Toolpath) -> bool {
    a.moves.len() == b.moves.len()
        && a.moves.iter().zip(&b.moves).all(|(x, y)| {
            x.move_type.feed_rate().map(f64::to_bits) == y.move_type.feed_rate().map(f64::to_bits)
        })
}
