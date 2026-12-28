use std::sync::Arc;

use rs_cam_core::geo::{BoundingBox3, P3};
use rs_cam_core::session::{HolderCheckStamp, ToolpathConfig};

use rs_cam_core::compute::simulate::{
    SimGroupEntry, SimToolpathEntry, entry_metrics_not_applicable, entry_tool_fields,
    group_stock_cut_direction,
};
use rs_cam_core::compute::tool_config::ToolConfig;
use rs_cam_core::compute::transform::{FaceUp, ZRotation};

use crate::compute::{CollisionRequest, ComputeBackend, ComputeLane, SimulationRequest};
use crate::state::freshness::{FreshnessState, freshness_at};
use crate::state::simulation::HolderCheckScope;
use crate::state::toolpath::ToolpathId;

use super::super::AppController;

impl<B: ComputeBackend> AppController<B> {
    // ── Simulation helpers ───────────────────────────────────────────────

    pub(crate) fn handle_reset_simulation(&mut self) {
        self.reset_simulation();
    }

    /// Mark the viewport simulation out of date after an edit, and keep it
    /// (GUI fix plan stage 7, F02, operator ruling O5).
    ///
    /// The door of every edit. It cancels the Analysis lane, so a run or a
    /// collision check in flight cannot land on the edited project, and it
    /// clears the submit stamps that the lane carried. It stops the
    /// playback. It keeps `results`, `last_run`, the playhead, the live
    /// stock, `checks` and the collision markers (the markers draw
    /// `checks`), so the viewport shows the old stock.
    ///
    /// `simulation_freshness` then reads `SimFreshness::EditedSince`, and
    /// `SimulationState::cached_verdict_findings` builds the findings from
    /// empty evidence: an old finding never counts as current.
    pub(crate) fn mark_simulation_out_of_date(&mut self) {
        self.compute.cancel_lane(ComputeLane::Analysis);
        let sim = &mut self.state.simulation;
        sim.submitted_simulation_epoch = None;
        sim.submitted_edit_counter = None;
        sim.submitted_collision_epoch = None;
        sim.submitted_collision_scope = None;
        sim.submitted_collision_stamp = None;
        sim.playback.playing = false;
    }

    /// Clear all cached simulation state. Only Reset calls it; an edit
    /// calls [`Self::mark_simulation_out_of_date`].
    pub(crate) fn reset_simulation(&mut self) {
        self.compute.cancel_lane(ComputeLane::Analysis);
        let sim = &mut self.state.simulation;
        sim.results = None;
        sim.playback = Default::default();
        sim.checks = Default::default();
        sim.last_run = None;
        sim.submitted_edit_counter = None;
        sim.submitted_simulation_epoch = None;
        self.clear_collision_markers();
    }

    /// Tell the operator that a run which did not land left the view empty
    /// (M1, memory programme 2026-10-01).
    ///
    /// The submit door released the view artifacts of the previous run
    /// (`SimulationState::release_for_new_run`). A cancelled or failed run
    /// has nothing to put back, so the freshness reads
    /// `SimFreshness::Released { in_flight: false }`: the view shows no
    /// stock, and the core still holds the previous simulation. This
    /// notification names that state, so the old result does not vanish
    /// silently. `outcome` is the past participle the message uses:
    /// "cancelled" or "failed".
    ///
    /// Call this AFTER the drain consumed the submit stamps. The call posts
    /// only on that `Released` arm. It posts nothing when the view holds a
    /// result, when the core holds no simulation, or when Reset cleared
    /// `last_run`: then no previous run was released.
    pub(crate) fn note_simulation_did_not_land(&mut self, outcome: &str) {
        if !matches!(
            self.state.simulation_freshness(),
            crate::state::freshness::SimFreshness::Released { in_flight: false }
        ) {
            return;
        }
        self.push_notification(
            format!(
                "Simulation {outcome}. The viewport released the previous simulation when \
                 this run started, so it shows no simulated stock. Rest operations still \
                 use the previous simulation. Run the simulation again to see the stock."
            ),
            super::super::Severity::Warning,
        );
    }

    pub(crate) fn handle_sim_jump_to_move(&mut self, move_idx: usize) {
        if self.state.simulation.has_results() {
            let total = self.state.simulation.total_moves();
            self.state.simulation.playback.playing = false;
            self.state.simulation.playback.current_move = move_idx.min(total);
        }
    }

    pub(crate) fn handle_sim_step_forward(&mut self) {
        if self.state.simulation.has_results() {
            let total = self.state.simulation.total_moves();
            let pb = &mut self.state.simulation.playback;
            pb.playing = false;
            pb.current_move = (pb.current_move + 1).min(total);
        }
    }

    pub(crate) fn handle_sim_step_backward(&mut self) {
        if self.state.simulation.has_results() {
            let pb = &mut self.state.simulation.playback;
            pb.playing = false;
            pb.current_move = pb.current_move.saturating_sub(1);
        }
    }

    pub(crate) fn handle_sim_jump_to_start(&mut self) {
        if self.state.simulation.has_results() {
            let pb = &mut self.state.simulation.playback;
            pb.playing = false;
            pb.current_move = 0;
        }
    }

    pub(crate) fn handle_sim_jump_to_end(&mut self) {
        if self.state.simulation.has_results() {
            let total = self.state.simulation.total_moves();
            let pb = &mut self.state.simulation.playback;
            pb.playing = false;
            pb.current_move = total;
        }
    }

    pub(crate) fn handle_sim_jump_to_op_start(&mut self, boundary_idx: usize) {
        if let Some(start) = self
            .state
            .simulation
            .boundaries()
            .get(boundary_idx)
            .map(|b| b.start_move)
        {
            self.state.simulation.playback.playing = false;
            self.state.simulation.playback.current_move = start;
        }
    }

    /// Write the ONE stored simulation resolution (G-RESTRES), through
    /// `Command::SetSimulationResolution`.
    ///
    /// The Simulation panel, MCP `run_simulation` and MCP `generate_all`
    /// all take this door. A new value is a project edit: the file carries
    /// it, the rest rows it stales read WAIT, and a simulation at the old
    /// cell is gone from the viewport too.
    ///
    /// # Errors
    /// The session's refusal of a value that is not a positive cell size.
    pub(crate) fn set_simulation_resolution(
        &mut self,
        resolution: rs_cam_core::session::SimulationResolution,
    ) -> Result<rs_cam_core::session::Effects, rs_cam_core::session::SessionError> {
        let changed = self.state.session().simulation_resolution() != resolution;
        // `AppController::apply` mirrors the stale set and the simulation
        // drop (F096).
        let effects = self.apply(rs_cam_core::session::Command::SetSimulationResolution(
            rs_cam_core::session::SetSimulationResolutionArgs { resolution },
        ))?;
        if changed {
            self.state.gui.mark_edited();
        }
        Ok(effects)
    }

    /// Write the ONE stored feed modulation switch (operator ruling
    /// 2026-11-15), through `Command::SetFeedModulation`.
    ///
    /// The Simulation panel control (off, cap only, full; P32) and MCP (`set_feed_modulation`, the
    /// `feed_modulation` field of `run_simulation`) take this door. A new
    /// value is a project edit: the file carries it and the simulation
    /// drops. For any new value, `AppController::apply` reads each
    /// restored toolpath again (`Effects::modulated`).
    ///
    /// # Errors
    /// The refusal of the session. The command has none today.
    pub(crate) fn set_feed_modulation(
        &mut self,
        switch: rs_cam_core::session::FeedModulationSwitch,
    ) -> Result<rs_cam_core::session::Effects, rs_cam_core::session::SessionError> {
        let changed = self.state.session().feed_modulation() != switch;
        let effects = self.apply(rs_cam_core::session::Command::SetFeedModulation(
            rs_cam_core::session::SetFeedModulationArgs { switch },
        ))?;
        if changed {
            self.state.gui.mark_edited();
        }
        Ok(effects)
    }

    /// Build per-setup simulation groups.
    pub(crate) fn build_simulation_groups(
        &self,
        mut include_toolpath: impl FnMut(usize, &ToolpathConfig) -> bool,
        mut stop_after_setup: impl FnMut(usize) -> bool,
    ) -> Option<(Vec<SimGroupEntry>, Vec<ToolConfig>, BoundingBox3)> {
        // F-024 third-site fix: the world `stock_bbox` forwarded to the
        // worker must respect the stock's origin offset. Previously this
        // constructed a zero-rooted bbox (`(0,0,0)..(stock.x, stock.y,
        // stock.z)`), which dropped `stock.origin_{x,y,z}`. For AS001
        // (`origin_z = -12`) the toolpath cuts at world Z=-2 while the
        // bbox said the stock spanned Z=[0, 12] — the dexel grid never
        // matched the toolpath frame and `axial_engagement_mm` read the
        // full stock height instead of the commanded DOC. `ProjectSession::
        // stock_bbox()` delegates to `StockConfig::bbox()` which applies
        // the origin correctly.
        let stock_bbox = build_world_stock_bbox(self.state.session());

        let mut groups: Vec<SimGroupEntry> = Vec::new();
        // H1: the shoe of every entry, from the one core shoe plan (the
        // seventh shared decision, `entry_head_fit`).
        let shoe_of = self.state.session().resolved_shoe_lookup();
        let mut all_tools_flat: Vec<ToolConfig> = Vec::new();

        for (i, setup) in self.state.session().list_setups().iter().enumerate() {
            let mut toolpaths: Vec<SimToolpathEntry> = Vec::new();
            let mut tools: Vec<ToolConfig> = Vec::new();
            // F.4: mirrors `ProjectSession::run_simulation`'s phantom-
            // prior-stock scan (`rs_cam_core::compute::simulate::
            // PhantomPriorStockScan`) so the core and GUI builders can't
            // drift — see that type's doc comment for the validity rule.
            // Walked over every toolpath config in plan order, not just
            // the ones `include_toolpath` admits: "has this been
            // generated yet?" is session/GUI-runtime state, independent
            // of this particular request's scope.
            let mut phantom_scan = rs_cam_core::compute::simulate::PhantomPriorStockScan::default();
            for &tp_idx in setup.toolpath_indices() {
                let Some(tc) = self.state.session().toolpath_configs().get(tp_idx) else {
                    continue;
                };
                // G-RESTSTALE (M-C): the carve reads the CORE result, the
                // one `start` and every rest record compare against. The GUI
                // copy `rt.result` outlives a core drop on purpose (the
                // viewport keeps drawing it), so carving it put a superseded
                // toolpath into the rest snapshot while core held another.
                let rt = self.state.gui.toolpath_rt.get(&tc.id);
                let result = self.state.session().result_at(tp_idx);
                // G-STICKYEMPTY / G-RESTLEVELS: "a result exists" is the
                // answer of BOTH builders. Each carves every enabled result,
                // an empty one included (with no change), so an empty op gets
                // its own `prior_stocks` snapshot and never takes the phantom
                // slot the rest op after it needs. See
                // `contributes_simulated_motion`.
                phantom_scan.visit(
                    toolpaths.len(),
                    tc.enabled,
                    result.is_some(),
                    tc.id,
                    tc.stock_source,
                );

                if !include_toolpath(i, tc) {
                    continue;
                }
                let Some(result) = result else {
                    continue;
                };
                // The semantic trace stays viz-side (the drain adopts
                // `semantic_trace: None`), so it comes from `rt`, and only
                // when `rt` holds the same GEOMETRY core holds. Not the same
                // `Arc`: the feed modulation after each simulation swaps a
                // new `Arc` into core and leaves `rt` at the old one, with
                // the same moves.
                let semantic_trace = rt
                    .filter(|rt| {
                        rt.run.result().is_some_and(|held| {
                            Arc::ptr_eq(&held.annotated, result.annotated())
                                || rs_cam_core::compute::source_stock::carve_digest(
                                    &held.annotated.toolpath,
                                ) == rs_cam_core::compute::source_stock::carve_digest(
                                    result.toolpath(),
                                )
                        })
                    })
                    .and_then(|rt| rt.semantic_trace.clone());
                let Some(tool) = self
                    .state
                    .session()
                    .tools()
                    .iter()
                    .find(|t| Some(t.id) == tc.tool_id)
                else {
                    continue;
                };
                let metrics_not_applicable = entry_metrics_not_applicable(
                    result.is_drill_op(),
                    &result.annotated().toolpath,
                    &tc.operation,
                );
                // F029: the core builder refuses a tool outside its domain,
                // so this one builds no request either (parity).
                let (tool_def, flute_count, tool_summary) = match entry_tool_fields(tool) {
                    Ok(fields) => fields,
                    Err(e) => {
                        tracing::error!(tool = %tool.name, "simulation refused: {e}");
                        return None;
                    }
                };
                tools.push(tool.clone());
                toolpaths.push(SimToolpathEntry {
                    head: rs_cam_core::compute::simulate::entry_head_fit(
                        &self.state.session().machine().head,
                        shoe_of(tp_idx),
                    ),
                    id: tc.id,
                    name: tc.name.clone(),
                    annotated: Arc::clone(result.annotated()),
                    tool: tool_def,
                    tool_id: tool.id,
                    flute_count,
                    tool_summary,
                    semantic_trace,
                    spindle_rpm: tc.operation.spindle_rpm(),
                    metrics_not_applicable,
                    drill_op: result.drill_op().cloned(),
                    operation_config_hash: rs_cam_core::compute::simulate::hash_operation_config(
                        &tc.operation,
                    ),
                });
            }

            let phantom_prior_stock = phantom_scan.finish();
            // S2: the shared resolution of the setup's stock changes, the
            // same call core's builder makes.
            let stock_changes = rs_cam_core::compute::simulate::group_stock_changes(
                setup,
                self.state.session().models(),
            );
            // F.4: a setup whose every toolpath is still ungenerated
            // builds an empty `toolpaths` vec — but if the FIRST enabled
            // config in plan order is a pending `FromRemainingStock` op,
            // the "stock before it" is simply the setup's untouched
            // initial stock (zero predecessors to distrust), so the
            // phantom is still valid and the group must still be
            // emitted (with an empty `toolpaths` vec) to carry it.
            // S2: a setup with stock changes and no toolpath still emits a
            // group, so its changes reach the stock of the setups after it.
            if !toolpaths.is_empty() || phantom_prior_stock.is_some() || !stock_changes.is_empty() {
                all_tools_flat.extend(tools);

                // F-030: drive per-setup frame decisions through the shared
                // `SetupEvalContext` so the viz controller, viz worker, and
                // core simulate paths can never diverge again.
                let setup_ctx = rs_cam_core::session::SetupEvalContext::build(
                    self.state.session(),
                    setup.face_up,
                    setup.z_rotation,
                );

                // K1: the sixth shared decision, the same call as the core
                // builder.
                let obstacles = rs_cam_core::compute::simulate::group_obstacles(
                    setup,
                    self.state.session().models(),
                );
                groups.push(SimGroupEntry {
                    toolpaths,
                    direction: group_stock_cut_direction(setup.face_up),
                    // F-024's one door. An identity setup answers `None`, so
                    // the simulator grids the request's world `stock_bbox` —
                    // the frame the toolpath emits in. The viz worker
                    // re-derived this rule by hand from a non-optional mirror
                    // field until 2026-09-18 (CMP-19); this is the third and
                    // last site to take the shared accessor.
                    local_stock_bbox: setup_ctx.sim_local_stock_bbox(),
                    local_to_global: setup_ctx.local_to_global,
                    phantom_prior_stock,
                    stock_changes,
                    obstacles,
                });
            }

            if stop_after_setup(i) {
                break;
            }
        }

        if groups.is_empty() {
            return None;
        }
        Some((groups, all_tools_flat, stock_bbox))
    }

    /// The core request of a simulation or a plan carve over `groups`.
    ///
    /// The ONE builder of the viz core request: a simulation
    /// ([`Self::submit_simulation_for_groups`]) and a plan carve
    /// ([`Self::submit_plan_carve`], P2) take the same cell, mesh, machine and
    /// post values.
    fn core_simulation_request(
        &self,
        groups: Vec<SimGroupEntry>,
        stock_bbox: BoundingBox3,
    ) -> rs_cam_core::compute::simulate::SimulationRequest {
        // G-RESTRES: ONE stored project value sets the cell of every
        // simulation — a plain Run Simulation, a plan prefix, the closing
        // run, MCP and the CLI (operator ruling 2026-09-24). `Auto` is
        // worked out over the whole project in core, never from the tools
        // of this request, so a prefix and a full run agree.
        let request_resolution = self.state.session().simulation_resolution_mm();

        // The GUI is the one viewer surface (mesh on request): its run
        // builds the display mesh and, with a mesh model, the deviations.
        // Row 46: the model goes in the frame of `SimReads::Viewer`, which
        // is the world moved by the stock origin.
        let session = self.state.session();
        let deviation_model = session
            .models()
            .iter()
            .find_map(|m| m.mesh.as_ref())
            .map(|mesh| {
                if stock_bbox.min == P3::origin() {
                    return Arc::clone(mesh);
                }
                let frame = session.setup_transform_info(FaceUp::Top, ZRotation::Deg0);
                rs_cam_core::maps::geom_cache::cached_transform(mesh, &frame)
            });

        let machine = self.state.session().machine();
        let max_feed_mm_min = machine.max_feed_mm_min.max(1.0);
        // F-034/F-035 — build core's own context here, so the worker
        // forwards one value instead of re-assembling three loose fields.
        let kinematics = machine.kinematics.map(|kinematics| {
            rs_cam_core::compute::simulate::KinematicsContext {
                kinematics,
                max_feed_mm_min,
                // P20c: the gates grade the feed the machine reaches, as
                // `SimulationOptions::default()` does (surface parity).
                use_predicted_feed_in_gates: true,
            }
        });
        rs_cam_core::compute::simulate::SimulationRequest {
            groups,
            stock_bbox,
            stock_top_z: stock_bbox.max.z,
            resolution: request_resolution,
            spindle_rpm: self.state.session().post_config().spindle_speed,
            rapid_feed_mm_min: self
                .state
                .session()
                .post_config()
                .rapid_feed_mm_min(machine),
            reads: rs_cam_core::compute::simulate::SimReads::Viewer { deviation_model },
            kinematics,
        }
    }

    /// Submit a simulation request.
    ///
    /// Returns `true` when the request reached the analysis lane, or when
    /// the memory preflight refused it. A refusal is reported at once
    /// through [`Self::report_simulation_over_budget`], the path a lane
    /// `OverBudget` result takes, and that path also closes a plan step in
    /// flight. So the caller must not wait for a completion and must not
    /// record its own outcome either way.
    pub(crate) fn submit_simulation_for_groups(
        &mut self,
        groups: Vec<SimGroupEntry>,
        all_tools_flat: &[ToolConfig],
        stock_bbox: BoundingBox3,
        _model_setup_idx: Option<usize>,
        memoize_prefix: bool,
    ) -> bool {
        let _ = all_tools_flat;

        let core = self.core_simulation_request(groups, stock_bbox);

        // Memory programme wave 3, the preflight: refuse a run that even an
        // otherwise idle process cannot hold, BEFORE anything is released
        // or allocated. The view of the previous run stays, and the grid is
        // never coarsened in silence: the message names the cell that fits.
        // The default limit is half of the RAM (operator ruling
        // 2026-10-02); File > Preferences sets it.
        //
        // Sim perf item D (operator ruling OR6): before a refusal, a larger
        // display stride is tried. When one fits, the admission takes it;
        // the result states it (`display_degrade`), and the timeline banner
        // and the MCP reply show it. The grid, the stock, the cut trace and
        // the rest stock do not read the stride. A run that fits at stride
        // 1 keeps stride 1.
        //
        // Sim perf item C: the decision is the one core preflight, `admit`,
        // over the room of the backend. It runs with no limit too, so every
        // run holds an `Admission`. R1: a run that stores a prefix snapshot
        // books it.
        let need = rs_cam_core::budget::estimate::SimulationNeed::of_request(&core)
            .with_prefix_snapshot(memoize_prefix);
        let admission =
            match rs_cam_core::budget::estimate::admit(&self.compute.memory_room(), &need) {
                Ok(admission) => admission,
                Err(refusal) => {
                    let message =
                        refusal.describe(rs_cam_core::budget::estimate::PreflightJob::Simulation);
                    self.report_simulation_over_budget(message);
                    return true;
                }
            };

        // M1 (memory programme 2026-10-01): release the view artifacts of
        // the previous run BEFORE the new run starts, so the old and the new
        // result never exist together. The core simulation stays: rest
        // generation reads its prior stocks. See
        // `SimulationState::release_for_new_run` for what the operator sees
        // while the run works and after a cancel or a failure.
        //
        // The analysis lane is not cancelled here: `submit_simulation`
        // replaces the queued job itself. `reset_simulation` is not
        // used, because it also clears the holder-clearance verdict, and a
        // re-run does not change that verdict.
        self.state.simulation.release_for_new_run();
        self.pending_upload = true;

        // G-LATESIM (F2.10): record the project's edit state as it is NOW,
        // because that is the configuration this run answers. The drain used
        // to read the live counter when the result landed, which quietly
        // absorbed every edit made while the simulation ran.
        self.state.simulation.submitted_edit_counter = Some(self.state.gui.edit_counter);
        // D7 (W0c): the core's own half of the same rule. Every edit that
        // clears the simulation bumps the epoch, so a run that lands after
        // one carries a stamp the session refuses.
        self.state.simulation.submitted_simulation_epoch =
            Some(self.state.session().simulation_epoch());

        self.compute.submit_simulation(SimulationRequest {
            core,
            memoize_prefix,
            // `[diagnostics]`: the cut-trace file is off by default.
            artifacts: crate::compute::ArtifactPolicy::from_settings(
                &self.state.app_settings.diagnostics,
            ),
            admission,
        });
        true
    }

    /// Simulate every enabled toolpath at the panel's own resolution.
    ///
    /// Returns `false` when there was nothing to simulate and no request was
    /// submitted. A plan step must know that, or it would wait forever for a
    /// completion that will never drain.
    ///
    /// R1: the run stores a prefix snapshot on the analysis lane
    /// (`memoize_prefix: true`). After an edit of one toolpath, the next
    /// run resumes at the first entry that differs, inside the last group.
    /// The plan's closing simulation takes this door too. P2: a plan prefix
    /// step carves ([`Self::submit_plan_carve`]); it runs no simulation.
    pub(crate) fn run_simulation_with_all(&mut self) -> bool {
        let Some((groups, all_tools_flat, stock_bbox)) =
            self.build_simulation_groups(|_setup_idx, tc| tc.enabled, |_setup_idx| false)
        else {
            tracing::warn!("No computed toolpaths to simulate");
            self.push_notification(
                "No computed toolpaths to simulate".into(),
                super::super::Severity::Warning,
            );
            return false;
        };
        // `true` also for a preflight refusal: that path has reported it.
        self.submit_simulation_for_groups(groups, &all_tools_flat, stock_bbox, Some(0), true)
    }

    /// P2: carve the prior stock of `upto` for a plan step, on the analysis
    /// lane.
    ///
    /// The groups come from [`Self::build_simulation_groups`] with the
    /// filter "every ENABLED operation in setups `0..=setup_idx`", never a
    /// narrowed id list. The builder feeds the phantom scan the count of the
    /// operations its include filter ADMITTED, so dropping a generated
    /// operation that sits before the pending one shifts that count down and
    /// takes the stock BEFORE that operation's cuts. For a rest operation
    /// that is an over-cut, not a stale preview. The request is
    /// [`Self::core_simulation_request`]. A carve is not a
    /// simulation: it does not release the view, does not raise
    /// `pending_upload` and stamps no epoch, so the view simulation stays
    /// (constraint 3). The drain adopts the stock with
    /// `Command::AdoptPlanStock`.
    ///
    /// The memory preflight is the simulation preflight of the same request.
    /// It counts checkpoints and meshes that the carve does not build, so it
    /// refuses more than it must, never less. A refusal closes the step at
    /// once ([`Self::plan_carve_failed`]).
    ///
    /// Answers `false` when the builder produced no group: the plan records
    /// `Skipped`. `true` when the request reached the lane or the preflight
    /// refused it; the caller then waits for nothing and records nothing.
    pub(crate) fn submit_plan_carve(&mut self, setup_idx: usize, upto: ToolpathId) -> bool {
        let Some((groups, _all_tools_flat, stock_bbox)) =
            self.build_simulation_groups(|i, tc| i <= setup_idx && tc.enabled, |i| i == setup_idx)
        else {
            return false;
        };
        let core = self.core_simulation_request(groups, stock_bbox);
        let need = rs_cam_core::budget::estimate::SimulationNeed::of_request(&core);
        let admission =
            match rs_cam_core::budget::estimate::admit(&self.compute.memory_room(), &need) {
                Ok(admission) => admission,
                Err(refusal) => {
                    let message =
                        refusal.describe(rs_cam_core::budget::estimate::PreflightJob::PlanCarve);
                    self.plan_carve_failed(message);
                    return true;
                }
            };
        self.compute
            .submit_plan_carve(crate::compute::PlanCarveRequest {
                core,
                upto,
                admission,
            });
        true
    }

    pub(crate) fn run_simulation_with_ids(&mut self, ids: &[ToolpathId]) {
        let target_setup_idx = self.state.session().list_setups().iter().position(|s| {
            s.toolpath_indices().iter().any(|&tp_idx| {
                self.state
                    .session()
                    .toolpath_configs()
                    .get(tp_idx)
                    .is_some_and(|tc| ids.contains(&tc.id))
            })
        });
        let Some(target_setup_idx) = target_setup_idx else {
            tracing::warn!("No computed toolpaths to simulate");
            self.push_notification(
                "No computed toolpaths to simulate".into(),
                super::super::Severity::Warning,
            );
            return;
        };

        let Some((groups, all_tools_flat, stock_bbox)) = self.build_simulation_groups(
            |setup_idx, tc| {
                if setup_idx == target_setup_idx {
                    ids.contains(&tc.id)
                } else if setup_idx < target_setup_idx {
                    tc.enabled
                } else {
                    false
                }
            },
            |setup_idx| setup_idx == target_setup_idx,
        ) else {
            return;
        };
        let _submitted_or_refused = self.submit_simulation_for_groups(
            groups,
            &all_tools_flat,
            stock_bbox,
            Some(target_setup_idx),
            false,
        );
    }

    /// Operator ruling 2026-10-15: generate the fresh twin of rest
    /// toolpath `tp_id` and record both cycle times through
    /// `Command::AdoptRestFreshComparison`. The GUI button and the MCP
    /// `compare_rest_with_fresh` tool both take this door. It runs on the
    /// frame loop: one generation of the operation, on request only.
    pub(crate) fn compare_rest_with_fresh(
        &mut self,
        tp_id: ToolpathId,
    ) -> Result<rs_cam_core::compute::toolpath_stats::FreshTwinTime, String> {
        let (index, _) = self
            .state
            .session()
            .find_toolpath_config_by_id(tp_id)
            .ok_or_else(|| format!("no toolpath with id {}", tp_id.raw()))?;
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let args = self
            .state
            .session()
            .compare_rest_with_fresh(index, &cancel)
            .map_err(|e| e.to_string())?;
        let times = args.times;
        self.apply_quietly(rs_cam_core::session::Command::AdoptRestFreshComparison(
            args,
        ))
        .map(|_effects| times)
        .ok_or_else(|| "the session refused the fresh comparison".to_owned())
    }

    /// Submit the holder/shank clearance check.
    ///
    /// **It examines ONE toolpath** — the first that has a result, a cutter
    /// and a mesh — and the row it feeds is titled "Holder clearance" for the
    /// whole job. F2.13 (G-HOLDERSCOPE) does not widen the check: pricing a
    /// per-toolpath sweep needs a measurement this lane could not take
    /// (`run_collision_check` builds a spatial index and runs a drop-cutter
    /// query per 1 mm sample per assembly segment). It makes the verdict carry
    /// its own population instead, so the row states what it measured rather
    /// than reading Clear for operations it never asked about.
    ///
    /// MCP names its own toolpath: `request_collision_check_for_mcp`.
    ///
    /// The selection is unchanged, including the two things it does not do:
    /// it does not skip a DISABLED toolpath, and it does not look for the
    /// toolpath most likely to strike. The scope's `examined` counts the
    /// ENABLED toolpath it reached, so a verdict about a switched-off
    /// operation examines none of the job and cannot read as the job's.
    pub(crate) fn request_collision_check(&mut self) {
        let count = self.state.session().toolpath_configs().len();
        // The first toolpath with a current result and a matching tool and
        // model. With none, an out-of-date toolpath gives the reason (row 47).
        let mut out_of_date = None;
        let mut target = None;
        for index in 0..count {
            match self.holder_check_target(index) {
                Ok(found) => {
                    target = Some(found);
                    break;
                }
                Err(HolderCheckRefusal::OutOfDate(text)) => {
                    out_of_date.get_or_insert(text);
                }
                Err(HolderCheckRefusal::NoInput(_)) => {}
            }
        }
        let Some(target) = target else {
            let text = out_of_date.unwrap_or_else(|| {
                "No toolpath with STL mesh available for collision check".to_owned()
            });
            tracing::warn!("{text}");
            self.push_notification(text, super::super::Severity::Warning);
            return;
        };
        if let Err(text) = self.submit_holder_check(target) {
            tracing::warn!("{text}");
            self.push_notification(text, super::super::Severity::Error);
        }
    }

    /// The MCP `collision_check` door: check the toolpath at `index`, and
    /// hold `response_tx` until the result of THAT toolpath lands.
    ///
    /// A check that cannot start answers at once with the reason. The
    /// Analysis lane keeps one run, so a busy lane refuses: a submit would
    /// stop the simulation or the check that runs.
    #[cfg(feature = "mcp")]
    pub(crate) fn request_collision_check_for_mcp(
        &mut self,
        index: usize,
        response_tx: tokio::sync::oneshot::Sender<crate::mcp_bridge::McpResponse>,
    ) {
        use crate::mcp_bridge::{McpResponse, PendingCollisionCheck};

        if self.pending_mcp.is_none() {
            let _ = response_tx.send(McpResponse {
                result: Err("MCP compute tracking not initialized".to_owned()),
            });
            return;
        }
        let lane = self.compute.lane_snapshot(ComputeLane::Analysis);
        let started = if lane.is_active() || lane.queue_depth > 0 {
            Err(
                "Collision check refused: a simulation or a check runs now. \
                 Wait for it to end, then ask again."
                    .to_owned(),
            )
        } else {
            self.holder_check_target(index)
                .map_err(HolderCheckRefusal::into_text)
                .and_then(|target| {
                    let toolpath_id = target.toolpath_id;
                    self.submit_holder_check(target).map(|()| toolpath_id)
                })
        };
        match started {
            Ok(toolpath_id) => {
                // A caller that still waits here lost its check: the lane was
                // idle. It gets an answer, not silence.
                self.notify_mcp_collision_error("Another collision check replaced this one");
                if let Some(pending) = self.pending_mcp.as_mut() {
                    pending.collision = Some(PendingCollisionCheck {
                        toolpath_id,
                        sender: response_tx,
                    });
                }
            }
            Err(error) => {
                let _ = response_tx.send(McpResponse {
                    result: Ok(rs_cam_mcp::server::json_str(
                        serde_json::json!({ "error": error }),
                    )),
                });
            }
        }
    }

    /// The inputs of a holder check of the toolpath at `index`, or the
    /// reason why it cannot run.
    ///
    /// Row 47: the mesh is in the frame of the setup NOW, so an out-of-date
    /// path is refused. `freshness_at` holds that rule. Its word `Disabled`
    /// hides the answer, so a disabled toolpath reads the core cache, as
    /// `freshness_at` does.
    fn holder_check_target(&self, index: usize) -> Result<HolderCheckTarget, HolderCheckRefusal> {
        let session = self.state.session();
        let tc = session.toolpath_configs().get(index).ok_or_else(|| {
            HolderCheckRefusal::NoInput(format!(
                "Collision check refused: no toolpath at index {index}"
            ))
        })?;
        let text = |why: &str| {
            format!(
                "Collision check refused: toolpath {index} '{}' {why}",
                tc.name
            )
        };
        let refuse = |why: &str| HolderCheckRefusal::NoInput(text(why));
        let annotated = self
            .state
            .gui
            .toolpath_rt
            .get(&tc.id)
            .and_then(|rt| rt.run.result())
            .map(|result| Arc::clone(&result.annotated))
            .ok_or_else(|| refuse("has no result. Generate it first."))?;
        let current = freshness_at(session, &self.state.gui, index).is_some_and(|state| {
            state.is_current()
                || (state == FreshnessState::Disabled && session.result_at(index).is_some())
        });
        if !current {
            return Err(HolderCheckRefusal::OutOfDate(text(
                "is out of date. Generate it first.",
            )));
        }
        let tool = session
            .tools()
            .iter()
            .find(|t| Some(t.id) == tc.tool_id)
            .cloned()
            .ok_or_else(|| refuse("has no tool."))?;
        // Row 45: the mesh in the frame of the setup, from the door that the
        // core check reads. The path is in that frame.
        let mesh = session
            .holder_check_mesh(index)
            .map_err(|e| refuse(&format!("has no mesh to check: {e}")))?
            .ok_or_else(|| refuse("has no model with a mesh."))?;
        Ok(HolderCheckTarget {
            index,
            toolpath_id: tc.id,
            enabled: tc.enabled,
            annotated,
            tool,
            mesh,
        })
    }

    /// Stamp the check and send it to the Analysis lane. An obstacle that
    /// does not resolve is the one refusal.
    fn submit_holder_check(&mut self, target: HolderCheckTarget) -> Result<(), String> {
        let HolderCheckTarget {
            index,
            toolpath_id,
            enabled,
            annotated,
            tool,
            mesh,
        } = target;
        // F2.13: the denominator is the ENABLED operation list, not the list
        // of toolpaths a check could examine. An operation with no mesh is one
        // this checker cannot reach, and counting it out of the denominator
        // would let the row read Clear for a job most of which was never
        // asked about.
        let population = self
            .state
            .session()
            .toolpath_configs()
            .iter()
            .filter(|tc| tc.enabled)
            .count();
        // K1: carry the setup's obstacles so the GUI check runs the
        // obstacle kernel too. An obstacle that cannot be resolved
        // REFUSES the check and names the obstacle; a check with no
        // obstacles would read as clear.
        let obstacles = match self.state.session().obstacle_set_for_toolpath(index) {
            Ok(obstacles) => obstacles,
            Err(e) => return Err(format!("Collision check refused: {e}")),
        };
        let join = self.state.session().obstacle_join_for_toolpath(index);
        // H1: the head and the shoe of this toolpath, and the stock box
        // of its setup, from the doors the core check reads.
        let head = self.state.session().head_fit_for_toolpath(index);
        let stock = self.state.session().setup_stock_box_for_toolpath(index);
        // G-HOLDERSTALE (F2.12): the core's simulation epoch as it
        // stands at SUBMIT, after the last refusal. A stamp with no submit
        // would sit there for an unrelated later arrival.
        //
        // W4: the epoch, not the GUI edit counter. Every input this check
        // reads reaches `ProjectSession::drop_simulation`, which is the
        // one site that moves it.
        self.state.simulation.submitted_collision_epoch =
            Some(self.state.session().simulation_epoch());
        // G-HOLDERSCOPE (F2.13): and the population it covers, for the same
        // reason.
        //
        // `examined` counts the ENABLED toolpath the check reached, and
        // `holder_check_target` can reach a DISABLED one — the Add/Remove
        // toggle flips the config and leaves the GUI result in place. A
        // verdict about motion the job does not contain examines NONE of
        // the job, so it stamps zero and the row refuses to call the job
        // clear. The arithmetic closes what the selection leaves open;
        // the selection itself is unchanged.
        self.state.simulation.submitted_collision_scope = Some(HolderCheckScope {
            examined: usize::from(enabled),
            population,
            position: Some(index + 1),
            toolpath_id: Some(toolpath_id),
        });
        // Row 6c, S2: the inputs of the check, for the record that the
        // session keeps. The check walks the path of the GUI result, so the
        // stamp stands only when the session holds that same path.
        let session = self.state.session();
        let stamp = session
            .result_at(index)
            .filter(|result| Arc::ptr_eq(result.annotated(), &annotated))
            .and_then(|_| HolderCheckStamp::capture(session, toolpath_id))
            .map(|stamp| (toolpath_id, stamp));
        self.state.simulation.submitted_collision_stamp = stamp;
        self.compute.submit_collision(CollisionRequest {
            toolpath_id,
            annotated,
            tool,
            mesh,
            obstacles,
            join,
            head,
            stock: Some(stock),
        });
        Ok(())
    }
}

/// Why a holder check cannot run. Each value is the full text.
enum HolderCheckRefusal {
    /// An input is absent: the toolpath, its result, its tool or its mesh.
    NoInput(String),
    /// The project changed after the generation (row 47).
    OutOfDate(String),
}

impl HolderCheckRefusal {
    fn into_text(self) -> String {
        match self {
            Self::NoInput(text) | Self::OutOfDate(text) => text,
        }
    }
}

/// The toolpath of one holder check, with the inputs that the GUI result and
/// the session give.
struct HolderCheckTarget {
    index: usize,
    toolpath_id: ToolpathId,
    enabled: bool,
    annotated: Arc<rs_cam_core::trace::toolpath_spans::AnnotatedToolpath>,
    tool: ToolConfig,
    mesh: Arc<rs_cam_core::mesh::TriangleMesh>,
}

/// Build the world-frame stock bbox for a simulation request.
///
/// Delegates to `ProjectSession::stock_bbox()` (which applies
/// `StockConfig::origin_{x,y,z}`). Factored out as a free function so
/// the controller's bbox construction can be exercised from unit tests
/// without needing a full `AppController<B>` instance.
///
/// **F-024 third-site fix (2026-05-25)**: the prior inline construction
/// in `build_simulation_groups` was `(0,0,0)..(stock.x, stock.y, stock.z)`
/// — it ignored the stock origin. For AS001 (`origin_z = -12`) the world
/// bbox should be `(-10,-10,-12)..(90, 90, 0)` but was being sent as
/// `(0,0,0)..(100, 100, 12)`. The simulator falls back to
/// `request.stock_bbox` when `local_stock_bbox` is `None` (the F-024
/// follow-up landed in commit `1dd1aa7`; CMP-19 moved the viz's copy of
/// the rule onto `SetupEvalContext::sim_local_stock_bbox`, the accessor
/// core's own builder calls), so the broken bbox was the dexel grid's
/// Z range — toolpath
/// cuts at world Z=-2 sat below every ray and `axial_engagement_mm` read
/// the full stock height instead of the commanded DOC.
pub(crate) fn build_world_stock_bbox(
    session: &rs_cam_core::session::ProjectSession,
) -> BoundingBox3 {
    session.stock_bbox()
}

/// M1 (memory programme 2026-10-01): a new run releases the view of the
/// previous run before it starts, and a run that does not land says so.
#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod release_for_new_run_m1 {
    use std::collections::HashMap;

    use rs_cam_core::dexel_stock::TriDexelStock;
    use rs_cam_core::geo::P3;
    use rs_cam_core::session::{AdoptSimulationArgs, Command};
    use rs_cam_core::stock::stock_mesh::StockMesh;

    use super::*;
    use crate::compute::{
        ComputeError, ComputeMessage, ComputeRequest, GenerationControl, LaneSnapshot,
        ToolpathSubmitOutcome,
    };
    use crate::state::freshness::SimFreshness;
    use crate::state::simulation::{SimulationResults, SimulationRunMeta};

    /// The id of the one prior stock the core simulation holds.
    const REST_OP: ToolpathId = ToolpathId::from_raw(7);

    /// A backend that counts simulation submits and hands back the
    /// messages a test queues.
    #[derive(Default)]
    struct QueueBackend {
        simulations: usize,
        queued: Vec<ComputeMessage>,
    }

    impl ComputeBackend for QueueBackend {
        fn memory_room(&self) -> rs_cam_core::budget::MemoryRoom {
            rs_cam_core::budget::MemoryRoom::UNLIMITED
        }
        fn submit_toolpath(&mut self, _request: ComputeRequest) -> ToolpathSubmitOutcome {
            ToolpathSubmitOutcome::Queued
        }
        fn submit_simulation(&mut self, _request: SimulationRequest) {
            self.simulations += 1;
        }
        fn submit_collision(&mut self, _request: CollisionRequest) {}
        fn cancel_lane(&mut self, _lane: ComputeLane) {}
        fn drain_results(&mut self) -> Vec<ComputeMessage> {
            std::mem::take(&mut self.queued)
        }
        fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
            LaneSnapshot::idle(lane)
        }
        fn generation_control(&self) -> GenerationControl {
            GenerationControl::detached()
        }
    }

    fn bbox() -> BoundingBox3 {
        BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(20.0, 20.0, 10.0),
        }
    }

    fn mesh() -> StockMesh {
        StockMesh {
            vertices: vec![0.0; 9],
            indices: vec![0, 1, 2],
            colors: vec![0.5; 9],
            material_slots: Vec::new(),
        }
    }

    /// A controller that holds a landed run on BOTH sides: the core
    /// simulation with one prior stock (what rest generation reads), and
    /// the view with its heavy artifacts.
    fn controller_holding_a_run() -> AppController<QueueBackend> {
        let mut controller = AppController::with_backend(QueueBackend::default());
        let prior = Arc::new(TriDexelStock::from_bounds(&bbox(), 1.0));
        let mut prior_stocks = HashMap::new();
        let _ = prior_stocks.insert(REST_OP, Arc::clone(&prior));
        let core = rs_cam_core::compute::simulate::SimulationResult {
            display: Some(rs_cam_core::compute::simulate::SimDisplay {
                mesh: std::sync::Arc::new(mesh()),
                deviations: None,
            }),
            total_moves: 10,
            boundaries: Vec::new(),
            checkpoints: Vec::new(),
            rapid_collisions: Vec::new(),
            rapid_collision_move_indices: Vec::new(),
            cut_trace: None,
            column_grid_cell_mm: 1.0,
            prior_stocks: prior_stocks.clone(),
            prior_stock_sources: HashMap::new(),
            display_degrade: None,
            group_starts: Vec::new(),
            stock_change_volumes: Vec::new(),
            obstacle_collisions: Vec::new(),
            non_centre_cutting_descents: Vec::new(),
            flute_overreach: Vec::new(),
            body_contacts: Vec::new(),
            undecided_rapids: Vec::new(),
            thin_wood: Vec::new(),
        };
        let epoch = controller.state.session().simulation_epoch();
        let _ = controller
            .state
            .apply(Command::AdoptSimulation(AdoptSimulationArgs {
                result: Box::new(core),
                coverage_checkpoints: Vec::new(),
                epoch,
                modulation: None,
            }))
            .expect("the fixture epoch is the live epoch");
        let core_run = controller.state.session().simulation_run();

        let sim = &mut controller.state.simulation;
        sim.results = Some(SimulationResults {
            mesh: std::sync::Arc::new(mesh()),
            total_moves: 10,
            boundaries: Vec::new(),
            setup_boundaries: Vec::new(),
            checkpoints: Vec::new(),
            selected_toolpaths: None,
            playback_data: Vec::new(),
            stock_bbox: bbox(),
            cut_trace: None,
            cut_trace_path: None,
            column_grid_cell_mm: 1.0,
            prior_stocks,
        });
        sim.last_run = Some(SimulationRunMeta {
            epoch: None,
            core_run,
        });
        sim.playback.live_stock = Some(TriDexelStock::from_bounds(&bbox(), 1.0));
        sim.playback.live_stock_group = Some(0);
        sim.playback.live_sim_move = 4;
        sim.playback.current_move = 4;
        sim.playback.display_mesh = Some(mesh());
        sim.playback.display_mesh_move = Some(4);
        sim.playback.display_deviations = Some(vec![0.0; 3]);
        sim.checks.rapid_collision_move_indices = vec![3];
        assert_eq!(
            controller.state.simulation_freshness(),
            SimFreshness::Current,
            "the control: the fixture holds a current run"
        );
        controller
    }

    fn submit(controller: &mut AppController<QueueBackend>) {
        controller.submit_simulation_for_groups(Vec::new(), &[], bbox(), None, false);
        assert_eq!(controller.compute.simulations, 1, "the run must submit");
    }

    fn release_notice(controller: &AppController<QueueBackend>) -> Option<String> {
        controller
            .notifications()
            .iter()
            .map(|n| n.message.clone())
            .find(|m| m.contains("released the previous simulation"))
    }

    #[test]
    fn a_new_run_releases_the_previous_view_before_it_starts_m1() {
        let mut controller = controller_holding_a_run();
        submit(&mut controller);

        let sim = &controller.state.simulation;
        assert!(sim.results.is_none(), "the old view result must be gone");
        assert!(
            sim.playback.live_stock.is_none(),
            "the live stock must be gone"
        );
        assert_eq!(sim.playback.live_stock_group, None);
        assert_eq!(sim.playback.live_sim_move, 0);
        assert_eq!(sim.playback.current_move, 0);
        assert!(sim.playback.display_mesh.is_none());
        assert_eq!(sim.playback.display_mesh_move, None);
        assert!(sim.playback.display_deviations.is_none());
        assert!(sim.checks.rapid_collision_move_indices.is_empty());
        assert!(controller.pending_upload, "the viewport must drop its mesh");
        assert_eq!(
            controller.state.simulation_freshness(),
            SimFreshness::Released { in_flight: true },
            "a run in flight after a release reads Released, not the released result"
        );
    }

    #[test]
    fn a_new_run_keeps_the_core_prior_stocks_for_rest_generation_m1() {
        let mut controller = controller_holding_a_run();
        submit(&mut controller);

        let core = controller
            .state
            .session()
            .simulation_result()
            .expect("the core simulation stays while the new run works");
        assert!(
            core.prior_stocks.contains_key(&REST_OP),
            "rest generation reads this snapshot; the release must not touch it"
        );
    }

    #[test]
    fn a_cancelled_run_reads_released_and_names_the_release_m1() {
        let mut controller = controller_holding_a_run();
        submit(&mut controller);
        controller
            .compute
            .queued
            .push(ComputeMessage::Simulation(Err(ComputeError::Cancelled)));
        controller.drain_compute_results();

        assert_eq!(
            controller.state.simulation_freshness(),
            SimFreshness::Released { in_flight: false },
            "nothing came back to show, and the core holds the released run"
        );
        assert!(
            controller.state.session().simulation_result().is_some(),
            "the core still holds the previous simulation"
        );
        let notice = release_notice(&controller)
            .expect("a cancelled run must say that the view released the old result");
        assert!(notice.starts_with("Simulation cancelled."), "{notice}");
    }

    #[test]
    fn a_failed_run_reads_released_and_names_the_release_m1() {
        let mut controller = controller_holding_a_run();
        submit(&mut controller);
        controller
            .compute
            .queued
            .push(ComputeMessage::Simulation(Err(ComputeError::Message(
                "fixture failure".to_owned(),
            ))));
        controller.drain_compute_results();

        assert_eq!(
            controller.state.simulation_freshness(),
            SimFreshness::Released { in_flight: false }
        );
        let notice = release_notice(&controller)
            .expect("a failed run must say that the view released the old result");
        assert!(notice.starts_with("Simulation failed."), "{notice}");
    }

    /// The control for the two tests above: with no previous simulation
    /// nothing was released, and the notice would be false.
    #[test]
    fn a_first_run_that_is_cancelled_posts_no_release_notice_m1() {
        let mut controller = AppController::with_backend(QueueBackend::default());
        submit(&mut controller);
        controller
            .compute
            .queued
            .push(ComputeMessage::Simulation(Err(ComputeError::Cancelled)));
        controller.drain_compute_results();

        assert_eq!(controller.state.simulation_freshness(), SimFreshness::NoRun);
        assert_eq!(release_notice(&controller), None);
    }

    /// A stock edit that drops the session's simulation (F096).
    fn stock_edit(controller: &AppController<QueueBackend>) -> Command {
        let mut stock = controller.state.session().stock_config().clone();
        stock.x += 1.0;
        Command::SetStockConfig(rs_cam_core::session::SetStockConfigArgs {
            stock: Box::new(stock),
        })
    }

    /// F096: the state door raises the simulation flag, and the frame
    /// loop marks the view out of date when it discharges the flag. The
    /// view keeps the result (stage 7 F02, operator ruling O5).
    #[test]
    fn the_state_door_raises_the_simulation_flag_f096() {
        let mut controller = controller_holding_a_run();
        let command = stock_edit(&controller);
        let effects = controller
            .state
            .apply(command)
            .expect("the stock edit applies");
        assert!(
            effects.simulation_cleared,
            "non-vacuity: the stock edit drops the session's simulation"
        );
        assert!(
            controller.state.panel_side_effects.simulation_out_of_date,
            "the state door must raise the flag for the frame loop"
        );
        assert!(
            controller.state.simulation.results.is_some(),
            "the view keeps the result before the discharge"
        );
        controller.discharge_panel_side_effects();
        assert!(
            controller.state.simulation.results.is_some(),
            "the discharge must keep the view simulation"
        );
        assert!(
            matches!(
                controller.state.simulation_freshness(),
                SimFreshness::EditedSince(_)
            ),
            "the discharge must leave the view simulation out of date"
        );
    }

    /// F096: the controller door marks the view out of date at once, and
    /// the frame loop owes nothing after it. Every controller and MCP
    /// write takes this door, so an MCP row that drops the session's
    /// simulation marks the view out of date too. The view keeps the
    /// result (stage 7 F02, operator ruling O5).
    #[test]
    fn the_controller_door_marks_the_view_out_of_date_at_once_f096() {
        let mut controller = controller_holding_a_run();
        let command = stock_edit(&controller);
        let effects = controller.apply(command).expect("the stock edit applies");
        assert!(effects.simulation_cleared, "non-vacuity");
        assert!(
            controller.state.simulation.results.is_some(),
            "the controller door must keep the view simulation"
        );
        assert!(
            !controller.state.panel_side_effects.simulation_out_of_date,
            "the controller door did the work, so no flag stays raised"
        );
        assert!(
            matches!(
                controller.state.simulation_freshness(),
                SimFreshness::EditedSince(_)
            ),
            "the controller door must mark the view out of date at once"
        );
    }

    /// F056: a refused command reaches the caller as `Err`, and the door
    /// raises nothing.
    #[test]
    fn a_refused_command_raises_nothing_f056() {
        let mut controller = controller_holding_a_run();
        let refused = controller.apply(Command::SetSimulationResolution(
            rs_cam_core::session::SetSimulationResolutionArgs {
                resolution: rs_cam_core::session::SimulationResolution::Fixed(-1.0),
            },
        ));
        assert!(refused.is_err(), "a cell that is not positive must refuse");
        assert!(!controller.state.panel_side_effects.simulation_out_of_date);
        assert!(
            controller.state.simulation.results.is_some(),
            "a refusal must leave the view simulation alone"
        );
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod the_deviation_model_is_copied_once_g_devframe {
    use rs_cam_core::compute::StockConfig;
    use rs_cam_core::maps::geom_cache::cached_transform;
    use rs_cam_core::mesh::{TriangleMesh, make_test_flat};
    use rs_cam_core::session::{LoadedModel, ProjectSessionBuilder};

    use super::*;

    /// Row 46: the simulation request holds the model itself for a stock at
    /// the world origin. For another stock it holds ONE moved copy: a second
    /// run, and a turned setup that generates between the runs, copy nothing.
    #[test]
    fn each_run_takes_the_same_copy_g_devframe() {
        for origin_x in [0.0, 5.0] {
            let mesh = Arc::new(make_test_flat(20.0));
            let mut builder = ProjectSessionBuilder::new().stock(StockConfig {
                origin_x,
                origin_y: 0.0,
                origin_z: 0.0,
                auto_from_model: false,
                ..StockConfig::default()
            });
            let _ = builder.add_model(LoadedModel {
                id: rs_cam_core::ids::ModelId::from_raw(0),
                path: std::path::PathBuf::from("flat.stl"),
                name: "Flat".to_owned(),
                kind: None,
                mesh: Some(Arc::clone(&mesh)),
                items: Default::default(),
                enriched_mesh: None,
                units: None,
                winding_report: None,
                load_error: None,
                import_options: Default::default(),
                import_report: None,
                drawing: Default::default(),
            });
            let mut controller = AppController::new();
            controller.state.replace_session(builder.build());
            let taken = || -> Arc<TriangleMesh> {
                let stock_bbox = build_world_stock_bbox(controller.state.session());
                let request = controller.core_simulation_request(Vec::new(), stock_bbox);
                Arc::clone(request.reads.deviation_model().expect("a mesh model"))
            };
            let first = taken();
            assert_eq!(Arc::ptr_eq(&first, &mesh), origin_x == 0.0);
            let turned = controller
                .state
                .session()
                .setup_transform_info(FaceUp::Top, ZRotation::Deg90);
            let _ = cached_transform(&mesh, &turned);
            assert!(Arc::ptr_eq(&first, &taken()), "origin X {origin_x}");
        }
    }
}
