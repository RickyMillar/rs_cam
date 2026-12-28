use std::time::{Duration, Instant};

use crate::render::RenderResources;
use crate::render::sim_render::SimMeshGpuData;

use super::RsCamApp;

impl RsCamApp {
    /// Load the nearest checkpoint mesh for backward scrubbing.
    ///
    /// M2 (memory programme 2026-10-01): a checkpoint builds its display mesh
    /// on the first read, from the local stock the simulator kept for it. The
    /// build is the one the simulator ran eagerly before, so the picture is
    /// the same. This path keeps ONE checkpoint mesh in the cache: it releases
    /// every other checkpoint's mesh before it reads the one it shows.
    ///
    /// Degrade 4b (memory programme 2026-10-01): a checkpoint builds its mesh
    /// at the display stride of its run (`SimCheckpointMesh::display_stride`),
    /// so a scrub mesh matches the composite mesh with no change here.
    pub(super) fn load_checkpoint_for_move(&mut self, move_idx: usize, frame: &mut eframe::Frame) {
        if let Some(cp_idx) = self
            .controller
            .state()
            .simulation
            .checkpoint_for_move(move_idx)
        {
            let Some(results) = self.controller.state_mut().simulation.results.as_mut() else {
                return;
            };
            for (i, checkpoint) in results.checkpoints.iter_mut().enumerate() {
                if i != cp_idx {
                    checkpoint.release_mesh();
                }
            }
            let mut mesh = match results.checkpoints.get(cp_idx) {
                Some(c) => c.mesh().clone(),
                None => return,
            };
            // Checkpoint mesh is in global stock frame — transform to active
            // setup's local frame so it matches the tool position.
            self.transform_mesh_to_local_frame(&mut mesh, move_idx);
            // A checkpoint mesh is not the final composite: no deviation
            // colours on it (render review 2026-10-09, F4).
            let colors = self.compute_sim_colors(&mesh, false);
            {
                let pb = &mut self.controller.state_mut().simulation.playback;
                pb.display_mesh = Some(mesh);
                pb.display_mesh_move = Some(move_idx);
                pb.display_mesh_preview = false;
                pb.display_mesh_is_final = false;
                pb.last_mesh_upload_at = Some(Instant::now());
            }
            if let Some(rs) = frame.wgpu_render_state() {
                #[expect(
                    clippy::unwrap_used,
                    reason = "display_mesh was set to Some on the line above."
                )]
                let mesh_ref = self
                    .controller
                    .state()
                    .simulation
                    .playback
                    .display_mesh
                    .as_ref()
                    .unwrap();
                let mut renderer = rs.renderer.write();
                #[expect(
                    clippy::unwrap_used,
                    reason = "RenderResources inserted in RsCamApp::new; always present."
                )]
                let resources: &mut RenderResources =
                    renderer.callback_resources.get_mut().unwrap();
                let updated = resources
                    .sim_mesh_data
                    .as_mut()
                    .is_some_and(|data| data.update_mesh_if_fits(&rs.queue, mesh_ref, &colors));
                if !updated {
                    resources.sim_mesh_data = SimMeshGpuData::from_heightmap_mesh_colored(
                        &rs.device,
                        &resources.gpu_limits,
                        mesh_ref,
                        &colors,
                    );
                }
            }
        }
    }

    /// Incrementally simulate the stock heightmap to match current_move.
    ///
    /// On forward playback this simulates the new moves since last frame.
    /// On backward scrub it resets from the nearest checkpoint heightmap.
    ///
    /// # Two frames, never mixed (G-LATERALSCRUB)
    ///
    /// Most setups replay into ONE stock in the zero-rooted stock-relative
    /// global frame, which is what keeps an earlier setup's cuts on screen
    /// while a later one replays. A **lateral** setup cannot: its tool axis is
    /// a global X/Y dexel axis, and `dexel_stock_to_mesh` turns only the Z
    /// grid into a closed solid — the side grids are appended as open surfaces
    /// with no boolean, so the cut is drawn inside an intact block and
    /// occluded by it. Such a group therefore replays into a **setup-local**
    /// stock, exactly as `compute/simulate.rs` simulates `group_stock`, and
    /// its mesh is mapped back with `local_to_global` exactly as the
    /// checkpoint meshes are — which is what makes live scrub and the
    /// checkpoint mesh finally agree on a lateral setup.
    ///
    /// The price, stated plainly: a lateral group's stock starts fresh at the
    /// group boundary, so cuts made by *earlier* setups are not shown while it
    /// replays. The simulator makes the same call: a lateral group's local
    /// stock starts fresh too (S0, `rs_cam_core::compute::stock_carry`).
    ///
    /// # The carry (S0)
    ///
    /// A Z-axis group starts from the final stock of the Z-axis group before
    /// it, mapped into its own frame. When the playhead crosses into a
    /// Z-axis group and no checkpoint of that group is at or before the
    /// playhead, playback resumes from that carried start stock, mapped into
    /// the global frame ([`carried_group_start_stock`]), and not from the
    /// playback stock of the group before it. The metrics, the gates and the
    /// checkpoint meshes read the carried stock, so the scrub shows the same
    /// material at the group boundary.
    ///
    /// # The frame maps no stock
    ///
    /// [`step_live_stock`] moves the live stock. A reset sends the start
    /// stock build to the analysis lane (`request_scrub_stock`); the frame
    /// keeps the mesh it shows until the drain installs the answer. The
    /// return value is `true` while that request is open, so the caller
    /// asks for a frame that drains the answer.
    ///
    /// With no `frame` (the web host) the mesh stays in
    /// `playback.display_mesh` and nothing goes to a GPU.
    pub(crate) fn update_live_sim(&mut self, frame: Option<&eframe::Frame>) -> bool {
        use rs_cam_core::stock::dexel_mesh::{
            dexel_stock_to_entry_surface_mesh, dexel_stock_to_mesh_strided,
        };

        let active = match step_live_stock(&mut self.controller) {
            LiveStep::Idle => return false,
            LiveStep::Waiting => return true,
            LiveStep::Stepped(active) => active,
        };
        let target_move = self.controller.state().simulation.playback.current_move;
        let wants_final_mesh = self.controller.state().simulation.wants_final_mesh();

        // Convert stock to mesh and upload to GPU. During continuous playback,
        // throttle this expensive UI-thread work; the playhead/tool still move
        // every frame, but full stock remesh/upload is capped to keep egui responsive.
        const LIVE_MESH_UPLOAD_INTERVAL: Duration = Duration::from_millis(50);
        let total_moves = self.controller.state().simulation.total_moves();
        let skip_mesh_refresh = {
            let pb = &self.controller.state().simulation.playback;
            pb.playing
                && target_move < total_moves
                && pb
                    .last_mesh_upload_at
                    .is_some_and(|last| last.elapsed() < LIVE_MESH_UPLOAD_INTERVAL)
        };
        if skip_mesh_refresh {
            return false;
        }

        if let Some(stock) = &self.controller.state().simulation.playback.live_stock {
            let total_start = Instant::now();
            let mesh_start = Instant::now();
            let stride = self.live_mesh_stride(stock);
            // A coarser solid is smaller than the preview surface, which
            // samples every cell.
            let use_preview_mesh = self.controller.state().simulation.playback.playing
                && stride == self.display_stride();
            // Which face of the live stock the tool enters from — which is a
            // question about the stock's own frame, not about the setup. In a
            // setup-local frame the tool always comes down local +Z, whatever
            // face is up in the world.
            let preview_direction = if active.frame.is_some() {
                rs_cam_core::dexel_stock::StockCutDirection::FromTop
            } else {
                self.controller
                    .state()
                    .simulation
                    .current_boundary()
                    .map_or(rs_cam_core::dexel_stock::StockCutDirection::FromTop, |b| {
                        b.direction
                    })
            };
            // F4: the final composite mesh is already in the global frame
            // and already holds its drill cylinders. It is the one mesh the
            // per-vertex deviations belong to.
            let final_mesh = if wants_final_mesh {
                self.controller
                    .state()
                    .simulation
                    .results
                    .as_ref()
                    .map(|r| (*r.mesh).clone())
            } else {
                None
            };
            let mesh_is_final = final_mesh.is_some();
            let mut mesh = if let Some(final_mesh) = final_mesh {
                final_mesh
            } else if use_preview_mesh {
                dexel_stock_to_entry_surface_mesh(stock, preview_direction)
            } else {
                // Degrade 4b: the paused live mesh takes the run's display
                // stride, as the composite and the checkpoint meshes do.
                dexel_stock_to_mesh_strided(stock, stride)
            };

            // Append the analytic drill walls for drill ops whose TP the
            // playhead has entered, as `SimCheckpointMesh::build_mesh` does.
            // `append_drill_cylinders` draws them only for a hole the mesh
            // grid cannot resolve, and clips them to the live stock, so a
            // later cut (for example a Bottom setup) removes them.
            if !mesh_is_final
                && let Some(results) = self.controller.state().simulation.results.as_ref()
            {
                let mut offset: usize = 0;
                let completed: Vec<&rs_cam_core::ops::drill_op::DrillOp> = results
                    .playback_data
                    .iter()
                    .filter_map(|pb_tp| {
                        let tp_start = offset;
                        offset += pb_tp.toolpath.moves.len();
                        // Same frame rule as the stamping loop above: a
                        // cylinder is in its entry's frame, and the mesh is
                        // still in the live stock's.
                        let same_frame = if active.frame.is_some() {
                            pb_tp.group == active.group
                        } else {
                            pb_tp.frame.is_none()
                        };
                        if same_frame && tp_start < target_move {
                            pb_tp.drill_op.as_deref()
                        } else {
                            None
                        }
                    })
                    .collect();
                if !completed.is_empty() {
                    // The walls are clipped to `stock`, the stock this mesh
                    // came from, and drawn only for a hole the mesh grid
                    // cannot resolve. The preview mesh samples every cell.
                    let stride = if use_preview_mesh { 1 } else { stride };
                    rs_cam_core::stock::dexel_mesh::append_drill_cylinders(
                        &mut mesh, stock, stride, &completed,
                    );
                }
            }

            // A setup-local stock's mesh reaches the shared zero-rooted global
            // frame by the SAME core helper the checkpoint meshes use — which
            // is what makes the two routes agree instead of drifting
            // (G-LATERALSCRUB). A global-frame stock is already there.
            if active.frame.is_some() && !mesh_is_final {
                let stock_min = self.controller.state().session().stock_bbox().min;
                mesh = rs_cam_core::compute::simulate::transform_stock_mesh_to_global(
                    &mesh,
                    &active.frame,
                    stock_min,
                );
            }

            // Transform mesh from global stock frame to the active setup's
            // local frame so it matches the tool position (already in local).
            self.transform_mesh_to_local_frame(&mut mesh, target_move);
            let mesh_elapsed = mesh_start.elapsed();

            let color_start = Instant::now();
            let colors = self.compute_sim_colors(&mesh, mesh_is_final);
            let color_elapsed = color_start.elapsed();
            {
                let pb = &mut self.controller.state_mut().simulation.playback;
                pb.display_mesh = Some(mesh);
                pb.display_mesh_move = Some(target_move);
                pb.display_mesh_preview = pb.playing && !mesh_is_final;
                pb.display_mesh_is_final = mesh_is_final;
                pb.last_mesh_upload_at = Some(Instant::now());
            }

            let mut upload_elapsed = Duration::ZERO;
            if let Some(rs) = frame.and_then(eframe::Frame::wgpu_render_state) {
                let upload_start = Instant::now();
                #[expect(
                    clippy::unwrap_used,
                    reason = "display_mesh was set to Some on the line above."
                )]
                let mesh_ref = self
                    .controller
                    .state()
                    .simulation
                    .playback
                    .display_mesh
                    .as_ref()
                    .unwrap();
                let mut renderer = rs.renderer.write();
                #[expect(
                    clippy::unwrap_used,
                    reason = "RenderResources inserted in RsCamApp::new; always present."
                )]
                let resources: &mut RenderResources =
                    renderer.callback_resources.get_mut().unwrap();
                let updated = resources
                    .sim_mesh_data
                    .as_mut()
                    .is_some_and(|data| data.update_mesh_if_fits(&rs.queue, mesh_ref, &colors));
                if !updated {
                    resources.sim_mesh_data = SimMeshGpuData::from_heightmap_mesh_colored(
                        &rs.device,
                        &resources.gpu_limits,
                        mesh_ref,
                        &colors,
                    );
                }
                upload_elapsed = upload_start.elapsed();
            }

            let total_elapsed = total_start.elapsed();
            if total_elapsed > Duration::from_millis(16) {
                tracing::debug!(
                    target_move,
                    mesh_ms = mesh_elapsed.as_secs_f64() * 1000.0,
                    color_ms = color_elapsed.as_secs_f64() * 1000.0,
                    upload_ms = upload_elapsed.as_secs_f64() * 1000.0,
                    total_ms = total_elapsed.as_secs_f64() * 1000.0,
                    "slow live simulation mesh refresh"
                );
            }
        }
        false
    }

    /// The stride of the live mesh of `stock`: the one of the run, or a
    /// coarser one when the web host asks for a smaller mesh.
    fn live_mesh_stride(&self, stock: &rs_cam_core::dexel_stock::TriDexelStock) -> u32 {
        let run = self.display_stride();
        #[cfg(feature = "web")]
        if let Some(fineness) = self.host_live_mesh {
            return run.max(fineness.stride(stock));
        }
        #[cfg(not(feature = "web"))]
        let _ = stock;
        run
    }

    /// The display stride of the shown simulation: `1` for the full
    /// resolution (memory programme 2026-10-01, degrade 4b). The live mesh
    /// takes it, so it agrees with the composite and the checkpoint meshes.
    ///
    /// It reads the view's checkpoints, not `ProjectSession`'s result: an
    /// edit drops the session's result while the view still shows the run.
    pub(super) fn display_stride(&self) -> u32 {
        self.controller
            .state()
            .simulation
            .results
            .as_ref()
            .and_then(|results| results.checkpoints.first())
            .map_or(1, |checkpoint| checkpoint.core.display_stride)
    }

    /// Return the (FaceUp, ZRotation, needs_transform) for the setup whose
    /// moves contain `move_idx` in the simulation timeline.
    pub(super) fn active_setup_orientation(
        &self,
        move_idx: usize,
    ) -> Option<(
        crate::state::job::FaceUp,
        crate::state::job::ZRotation,
        bool,
    )> {
        let sim = &self.controller.state().simulation;
        let sb = sim
            .setup_boundaries()
            .iter()
            .rev()
            .find(|sb| sb.start_move <= move_idx)?;
        let setup = self
            .controller
            .state()
            .session()
            .list_setups()
            .iter()
            .find(|s| s.id == sb.setup_id)?;
        let needs_transform = setup.face_up != crate::state::job::FaceUp::Top
            || setup.z_rotation != crate::state::job::ZRotation::Deg0;
        Some((setup.face_up, setup.z_rotation, needs_transform))
    }

    /// Update tool model position during simulation playback.
    pub(crate) fn update_sim_tool_position(&mut self, frame: Option<&eframe::Frame>) {
        use crate::render::sim_render::ToolGeometry;

        if !self.controller.state().simulation.has_results()
            || self.controller.state().simulation.total_moves() == 0
        {
            clear_playback_tool(&mut self.controller.state_mut().simulation.playback);
            return;
        }

        // Find the active simulated boundary first. This matches the exact
        // simulation timeline ordering (including multi-setup flips), instead
        // of assuming session toolpath-config order equals playback order.
        let current = self.controller.state().simulation.playback.current_move;
        let active = self
            .controller
            .state()
            .simulation
            .cursor_to_local_toolpath_move(current);
        let Some((_boundary_index, toolpath_id, local_idx)) = active else {
            clear_playback_tool(&mut self.controller.state_mut().simulation.playback);
            return;
        };

        let found = (|| {
            let state = self.controller.state();
            let session = state.session();
            let gui = &state.gui;
            let rt = gui.toolpath_rt.get(&toolpath_id);
            let result = rt.and_then(|r| r.run.result())?;
            let tp = result.toolpath();
            let motion = tp.moves.get(local_idx)?;
            let tool_info = session
                .find_toolpath_config_by_id(toolpath_id)
                .and_then(|(_, tc)| {
                    session
                        .tools()
                        .iter()
                        .find(|tool| Some(tool.id) == tc.tool_id)
                })
                .cloned()
                // F029: a tool outside its domain draws no ghost.
                .and_then(|tool| {
                    let tool_def = crate::compute::worker::helpers::build_cutter(&tool).ok()?;
                    Some((tool, tool_def))
                });
            // H2: the ghost draws the shoe where the check reads it: the
            // toolpath's resolved shoe from the one core shoe plan. A
            // toolpath with no plan row reads Clear, as the check does.
            let shoe = session
                .find_toolpath_config_by_id(toolpath_id)
                .and_then(|(index, _)| {
                    gui.shoe_plan
                        .plan(session)
                        .row(index)
                        .map(|row| row.resolved.position())
                })
                .unwrap_or_default();
            let tool_info = tool_info.map(|(tool, tool_def)| (tool, tool_def, shoe));
            // `peak_deflection_for_move` is a linear scan of the whole cut
            // trace (up to ~600k samples), and this runs every frame —
            // continuously, given the 100 ms MCP heartbeat. It is a pure
            // function of (trace, toolpath, move, tool, material), and
            // `tool_gpu_move == Some(current)` is exactly the condition under
            // which a previous frame already evaluated it for THIS move
            // against THIS trace: a completed simulation resets
            // `tool_gpu_move` to `None` (controller/events/compute.rs), as
            // does `clear_playback_tool`. So reuse the value the playback
            // state is already holding instead of rescanning.
            let deflection_mm = if state.simulation.playback.tool_gpu_move == Some(current) {
                state.simulation.playback.tool_deflection_mm
            } else {
                tool_info.as_ref().and_then(|(_, tool_def, _)| {
                    state
                        .simulation
                        .results
                        .as_ref()
                        .and_then(|results| results.cut_trace.as_deref())
                        .and_then(|trace| {
                            peak_deflection_for_move(
                                trace,
                                toolpath_id,
                                local_idx,
                                tool_def,
                                &session.stock_config().material,
                            )
                        })
                })
            };
            // Toolpath moves are in the emission frame (world for identity
            // setups); the display frame is zero-rooted local. Shift
            // identity-setup positions by -stock.origin so the tool marker
            // rides the displayed stock (audit 2026-06-12, finding 1).
            let display_shift = session
                .setup_of_toolpath_id(toolpath_id)
                .and_then(|idx| session.list_setups().get(idx))
                .map_or(rs_cam_core::geo::P3::new(0.0, 0.0, 0.0), |sd| {
                    crate::state::job::SetupFrame::of(sd)
                        .emission_to_display_shift(session.stock_config())
                });
            let pos = rs_cam_core::geo::P3::new(
                motion.target.x + display_shift.x,
                motion.target.y + display_shift.y,
                motion.target.z + display_shift.z,
            );
            Some((pos, tool_info, deflection_mm))
        })();

        let Some((pos, tool_info, deflection_mm)) = found else {
            clear_playback_tool(&mut self.controller.state_mut().simulation.playback);
            return;
        };

        {
            let pb = &mut self.controller.state_mut().simulation.playback;
            pb.tool_position = Some([pos.x, pos.y, pos.z]);
            pb.tool_deflection_mm = deflection_mm;
            if let Some((tool, tool_def, _)) = &tool_info {
                pb.tool_radius = tool.diameter / 2.0;
                pb.tool_type_label = tool.tool_type.label().to_owned();
                pb.tool_stickout = tool_def.stickout();
                pb.tool_cutting_length = rs_cam_core::tool::MillingCutter::length(tool_def);
            }
        }

        if self.controller.state().simulation.playback.tool_gpu_move == Some(current) {
            return;
        }

        if let Some((tool, tool_def, shoe)) = tool_info
            && let Some(rs) = frame.and_then(eframe::Frame::wgpu_render_state)
        {
            let geom = ToolGeometry::from_tool_config(&tool);
            let assembly_info = crate::render::sim_render::ToolBodyDraw::of(
                &tool_def,
                &self.controller.state().session().machine().head,
                shoe,
            );
            let mut renderer = rs.renderer.write();
            #[expect(
                clippy::unwrap_used,
                reason = "RenderResources inserted in RsCamApp::new; always present."
            )]
            let resources: &mut RenderResources = renderer.callback_resources.get_mut().unwrap();
            resources.tool_model_data = Some(
                crate::render::sim_render::ToolModelGpuData::from_tool_assembly_colored(
                    &rs.device,
                    &geom,
                    &assembly_info,
                    [pos.x as f32, pos.y as f32, pos.z as f32],
                    deflection_render_color(deflection_mm),
                ),
            );
            self.controller
                .state_mut()
                .simulation
                .playback
                .tool_gpu_move = Some(current);
        }
    }
}

/// What [`step_live_stock`] did in this frame.
pub(crate) enum LiveStep {
    /// Nothing to do: no change, a drag, no playback, or a failed scrub
    /// build for this target.
    Idle,
    /// A scrub stock request is open. The live stock did not move, and the
    /// frame must not remesh it.
    Waiting,
    /// The live stock is at the playhead, in the frame of this group.
    Stepped(ActivePlaybackGroup),
}

/// Move the live stock to the playhead (`playback.current_move`).
///
/// A forward move stamps the new moves into the live stock. A reset (a
/// backward scrub, or a group crossing) needs a new start stock: a
/// checkpoint stock, the carried start stock or a fresh stock. The frame
/// maps no stock: the reset sends the build to the analysis lane through
/// `AppController::request_scrub_stock`, and the drain installs the answer
/// (`adopt_scrub_stock`). While the request is open this function stamps
/// nothing and returns [`LiveStep::Waiting`]. A later reset to another
/// start stock sends a new request, and the newest request wins. A failed
/// build holds its target: the function stamps nothing, returns
/// [`LiveStep::Idle`] and asks again only for another start stock or group.
///
/// The drain gives the live stock fields the values that this function gave
/// them in the frame before the move off the UI thread. The forward stamp
/// then continues from the same state, so the end stock is the same bit for
/// bit.
#[expect(
    clippy::indexing_slicing,
    reason = "cp_idx is from enumerate over boundaries"
)]
pub(crate) fn step_live_stock<B: crate::compute::ComputeBackend>(
    controller: &mut crate::controller::AppController<B>,
) -> LiveStep {
    use crate::state::simulation::{ScrubStart, ScrubStock};

    let target_move = controller.state().simulation.playback.current_move;
    let live_move = controller.state().simulation.playback.live_sim_move;

    let playback_needs_full_mesh = {
        let pb = &controller.state().simulation.playback;
        pb.display_mesh_preview && !pb.playing && !pb.scrub_drag_active
    };
    // F4 (render review 2026-10-09): the Deviation mode at the end of
    // the run shows the final composite mesh, and every other state
    // shows the live stock. A change of mode or of play state swaps the
    // mesh, also when the playhead does not move.
    let wants_final_mesh = controller.state().simulation.wants_final_mesh();
    let final_mesh_mismatch =
        wants_final_mesh != controller.state().simulation.playback.display_mesh_is_final;
    if target_move == live_move
        && controller.state().simulation.playback.display_mesh_move == Some(target_move)
        && !playback_needs_full_mesh
        && !final_mesh_mismatch
    {
        // The shown stock is the stock at the playhead, so an open request
        // has nothing left to give.
        controller.state_mut().simulation.playback.scrub_stock = ScrubStock::Ready;
        return LiveStep::Idle; // nothing changed
    }

    // While the pointer is dragging a timeline/plot scrubber, do not replay
    // stock or rebuild/upload a mesh on the UI thread. The playhead and tool
    // marker stay responsive; the stock catches up on the first frame after
    // release because `live_sim_move` remains behind/ahead of `current_move`.
    if controller.state().simulation.playback.scrub_drag_active {
        return LiveStep::Idle;
    }

    // Quick presence check — the actual playback_data is read by reference
    // inside the forward-simulation block below to avoid a per-frame
    // clone of the (Toolpath, Tool, StockCutDirection) vec.
    let playback_empty = controller
        .state()
        .simulation
        .results
        .as_ref()
        .is_none_or(|r| r.playback_data.is_empty());
    if playback_empty {
        return LiveStep::Idle;
    }

    // Which playback entry owns `target_move`, and in what frame does its
    // group replay? Everything below keys off this: the live stock belongs
    // to exactly one group at a time, because two groups need not share a
    // frame.
    let Some(active) = controller
        .state()
        .simulation
        .results
        .as_ref()
        .and_then(|r| active_playback_group(&r.playback_data, target_move))
    else {
        return LiveStep::Idle;
    };

    // Reset when scrubbing backward, and also when the playhead has
    // crossed into a different setup group — the stock in hand may be in
    // the wrong frame for the new group entirely.
    let live_group = controller.state().simulation.playback.live_stock_group;
    if target_move < live_move || live_group != Some(active.group) {
        // Resume from the nearest checkpoint whose stock is in the frame
        // this group replays in. For a global-frame group that is any
        // global checkpoint at or before the playhead (the pre-existing
        // rule); for a setup-local group it must additionally be a
        // checkpoint from THIS group, since a local stock carries only its
        // own group's cuts.
        let boundaries = controller.state().simulation.boundaries();
        let mut best_cp: Option<usize> = None;
        for (i, b) in boundaries.iter().enumerate() {
            if b.end_move > target_move {
                continue;
            }
            let cp_is_local = controller
                .state()
                .simulation
                .checkpoints()
                .get(i)
                .is_some_and(|cp| cp.stock_local_to_global().is_some());
            let usable = if active.frame.is_some() {
                cp_is_local && b.end_move > active.start_move
            } else {
                !cp_is_local
            };
            if usable {
                best_cp = Some(i);
            }
        }

        // S0: crossing into a Z-axis group with no checkpoint of its own
        // yet. Resume from the group's carried start stock.
        let stock_bbox = controller.state().session().stock_bbox();
        let carried_start = if active.frame.is_none()
            && best_cp.is_none_or(|i| {
                boundaries
                    .get(i)
                    .is_none_or(|b| b.end_move <= active.start_move)
            }) {
            controller
                .state()
                .simulation
                .results
                .as_ref()
                .and_then(|r| carried_group_start_stock(r, active.group, &stock_bbox))
        } else {
            None
        };

        let request = if let Some(source) = carried_start {
            Some((source, ScrubStart::Carried, active.start_move))
        } else if let Some(cp_idx) = best_cp {
            // Item A: the checkpoint holds no playback twin. The scrub
            // stock is the local stock of the checkpoint, mapped to the
            // global frame (a lateral checkpoint: a clone). The lane
            // builds it from the shared checkpoint.
            controller
                .state()
                .simulation
                .checkpoints()
                .get(cp_idx)
                .map(|cp| {
                    (
                        crate::compute::ScrubStockSource::Checkpoint {
                            checkpoint: std::sync::Arc::clone(&cp.core),
                            stock_bbox,
                        },
                        ScrubStart::Checkpoint(cp_idx),
                        boundaries[cp_idx].end_move,
                    )
                })
        } else {
            // Before any usable checkpoint — reset to fresh stock in the
            // group's own frame, at the point that frame starts carving.
            let cell_size = controller.state().session().simulation_resolution_mm();
            let resume_move = if active.frame.is_some() {
                active.start_move
            } else {
                0
            };
            Some((
                crate::compute::ScrubStockSource::Fresh {
                    stock_bbox: active.stock_bbox,
                    cell_size,
                },
                ScrubStart::Fresh,
                resume_move,
            ))
        };
        // A checkpoint index with no checkpoint: the stock stays as it
        // is, as it did before the move off the UI thread.
        let Some((source, start, resume_move)) = request else {
            controller.state_mut().simulation.playback.live_stock_group = Some(active.group);
            return forward_stamp(controller, active, target_move);
        };
        // One request per target: an open request or a failed build for
        // this start stock and group holds the target. A failed target
        // keeps the shown stock and opens no request, so the frame asks for
        // no repaint.
        match controller.state().simulation.playback.scrub_stock {
            ScrubStock::Waiting(wait) if wait.start == start && wait.group == active.group => {
                return LiveStep::Waiting;
            }
            ScrubStock::Failed(failed) if failed.start == start && failed.group == active.group => {
                return LiveStep::Idle;
            }
            ScrubStock::Ready | ScrubStock::Waiting(_) | ScrubStock::Failed(_) => {
                controller.request_scrub_stock(source, start, active.group, resume_move);
                return LiveStep::Waiting;
            }
        }
    }

    // No reset: the stock in hand is the stock to stamp. An open request
    // belongs to a playhead that the operator left, so it goes.
    controller.state_mut().simulation.playback.scrub_stock = ScrubStock::Ready;
    forward_stamp(controller, active, target_move)
}

/// Stamp the moves from `live_sim_move` to `target_move` into the live
/// stock, in the frame of `active`.
fn forward_stamp<B: crate::compute::ComputeBackend>(
    controller: &mut crate::controller::AppController<B>,
    active: ActivePlaybackGroup,
    target_move: usize,
) -> LiveStep {
    // Now simulate forward from live_sim_move to target_move
    let current_live = controller.state().simulation.playback.live_sim_move;
    if current_live < target_move {
        // Take the stock out first. Doing this BEFORE we borrow
        // playback_data immutably means the upcoming `state()` read
        // can hold its borrow uninterrupted across the whole inner
        // loop — and lets us read playback_data by reference instead
        // of cloning a thousands-of-moves Vec every frame.
        let mut stock = controller.state_mut().simulation.playback.live_stock.take();

        if let Some(ref mut stock) = stock
            && let Some(results) = controller.state().simulation.results.as_ref()
        {
            let mut global_offset = 0;
            for pb_tp in &results.playback_data {
                let (toolpath, tool, direction, drill_op) = (
                    &pb_tp.toolpath,
                    &pb_tp.tool,
                    &pb_tp.direction,
                    &pb_tp.drill_op,
                );
                let tp_moves = toolpath.moves.len();
                let tp_start = global_offset;
                let tp_end = global_offset + tp_moves;

                // Never stamp an entry into a stock of a different frame.
                // A setup-local stock takes only its own group's entries;
                // the global stock takes only global-frame entries, which
                // is what skips lateral groups rather than carving them
                // into a side grid nothing renders (G-LATERALSCRUB).
                let stampable = if active.frame.is_some() {
                    pb_tp.group == active.group
                } else {
                    pb_tp.frame.is_none()
                };

                if stampable && tp_end > current_live && tp_start < target_move {
                    if let Some(drill_op_arc) = drill_op {
                        // Drill ops use analytical removal (DEXEL Step 3 PR1).
                        // `simulate_toolpath_range`'s degenerate-Z dexel
                        // stamping doesn't match the analytical kernel — and
                        // the live-sim mesh would diverge from the
                        // checkpoint mesh during forward scrub. `apply_drill_op`
                        // is idempotent, so re-calling on each forward replay
                        // is safe.
                        // `*direction` is the group's `cut_direction()`,
                        // and `drill_op_arc` is already frame-mapped into
                        // the global stock by `build_playback_data` — so
                        // a flipped setup carves upward here, matching the
                        // checkpoint meshes (G-DRILLFLIP).
                        stock.apply_drill_op(drill_op_arc, *direction);
                    } else {
                        let local_start = current_live.saturating_sub(tp_start);
                        let local_end = if target_move < tp_end {
                            target_move - tp_start
                        } else {
                            tp_moves
                        };

                        stock.simulate_toolpath_range(
                            toolpath,
                            tool.as_ref(),
                            *direction,
                            local_start,
                            local_end,
                        );
                    }
                }
                global_offset += tp_moves;
            }
        }

        // Put it back — fresh mutable borrow, no overlap with the
        // immutable borrow above (which dropped at the end of the
        // `if let` block).
        let pb = &mut controller.state_mut().simulation.playback;
        pb.live_stock = stock;
        pb.live_sim_move = target_move;
    }
    LiveStep::Stepped(active)
}

/// The setup group the live playback stock must belong to at `move_idx`, and
/// the frame it replays in.
pub(crate) struct ActivePlaybackGroup {
    group: usize,
    /// First move index of the group — where a setup-local stock starts from
    /// fresh, because a local stock carries only its own group's cuts.
    start_move: usize,
    /// `None` = the zero-rooted global playback frame; `Some(info)` = the
    /// setup-local frame (lateral setups — see
    /// [`crate::compute::worker::PlaybackToolpath::frame`]).
    frame: Option<rs_cam_core::compute::SetupTransformInfo>,
    /// Bounding box a fresh stock for this group is built from, in `frame`.
    stock_bbox: rs_cam_core::geo::BoundingBox3,
}

/// S0: the carried start stock of playback group `group`, in the ZERO-ROOTED
/// global playback frame. `None` when the run kept no start stock for it.
///
/// The group's first playback entry is also its first boundary and its
/// first checkpoint: the request builder pushes one of each per entry, in
/// the same order. The start stock is that entry's `prior_stocks` snapshot
/// (the carried stock, in the group's frame); the checkpoint names the frame
/// (`SimCheckpointMesh::mesh_frame`). `stock_bbox` is the WORLD stock box.
///
/// The return value is the build request, not the stock: the frame maps no
/// stock. The analysis lane runs [`crate::compute::ScrubStockSource::build`].
fn carried_group_start_stock(
    results: &crate::state::simulation::SimulationResults,
    group: usize,
    stock_bbox: &rs_cam_core::geo::BoundingBox3,
) -> Option<crate::compute::ScrubStockSource> {
    let first = results
        .playback_data
        .iter()
        .position(|e| e.group == group)?;
    let boundary = results.boundaries.get(first)?;
    let checkpoint = results.checkpoints.get(first)?;
    let start = results.prior_stocks.get(&boundary.id)?;
    Some(crate::compute::ScrubStockSource::CarriedStart {
        start: std::sync::Arc::clone(start),
        frame: checkpoint.core.mesh_frame.clone(),
        stock_bbox: *stock_bbox,
    })
}

/// Resolve `move_idx` to the group that owns it. A playhead parked at the very
/// end of the timeline belongs to the last group, not to nothing.
fn active_playback_group(
    data: &[crate::compute::worker::PlaybackToolpath],
    move_idx: usize,
) -> Option<ActivePlaybackGroup> {
    let mut offset = 0usize;
    let mut last: Option<ActivePlaybackGroup> = None;
    let mut group_start: Option<(usize, usize)> = None;
    for entry in data {
        let start = offset;
        offset += entry.toolpath.moves.len();
        let start_move = match group_start {
            Some((g, s)) if g == entry.group => s,
            _ => {
                group_start = Some((entry.group, start));
                start
            }
        };
        let here = ActivePlaybackGroup {
            group: entry.group,
            start_move,
            frame: entry.frame.clone(),
            stock_bbox: entry.stock_bbox,
        };
        if move_idx < offset {
            return Some(here);
        }
        last = Some(here);
    }
    last
}

fn clear_playback_tool(playback: &mut crate::state::simulation::SimulationPlayback) {
    playback.tool_position = None;
    playback.tool_deflection_mm = None;
    playback.tool_gpu_move = None;
}

fn peak_deflection_for_move(
    trace: &rs_cam_core::stock::simulation_cut::SimulationCutTrace,
    toolpath_id: rs_cam_core::ToolpathId,
    local_move: usize,
    tool: &rs_cam_core::tool::ToolDefinition,
    material: &rs_cam_core::material::Material,
) -> Option<f64> {
    trace
        .samples
        .iter()
        .filter(|sample| sample.toolpath_id == toolpath_id && sample.move_index == local_move)
        .filter_map(|sample| {
            // Effective feed per tooth (after kinematic prediction / F-039
            // modulation): the deflection gate's own door (P29-11 11-1, the
            // one point of a sample), so the live colour matches the
            // post-sim verdict.
            let eff_fz = rs_cam_core::tool_load::deflection::deflection_feed_per_tooth_mm(
                sample,
                tool,
                &trace.predicted_feeds,
            );
            // S6: the sample's own material through the one helper; a
            // not-judged sample gives no colour reading.
            let rs_cam_core::stock::cut_as::EffectiveMaterial::Judged(material) =
                trace.effective_material_for_sample(sample, material)
            else {
                return None;
            };
            rs_cam_core::tool_load::deflection::sample_tip_deflection_mm(
                tool, material, sample, eff_fz,
            )
        })
        .max_by(f64::total_cmp)
}

fn deflection_render_color(deflection_mm: Option<f64>) -> [f32; 3] {
    let Some(delta) = deflection_mm else {
        return crate::render::colors::TOOL_CUTTER;
    };
    if delta <= rs_cam_core::tool_load::deflection::WITHIN_BOUND_MM {
        [0.25, 0.95, 0.35]
    } else if delta <= rs_cam_core::tool_load::deflection::EXCEEDS_BOUND_MM {
        [1.0, 0.72, 0.20]
    } else {
        [1.0, 0.18, 0.12]
    }
}

#[cfg(test)]
mod scrub_tests;

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use rs_cam_core::compute::simulate::{
        SimGroupEntry, SimToolpathEntry, SimulationRequest, run_simulation,
    };
    use rs_cam_core::compute::tool_config::ToolMaterial;
    use rs_cam_core::compute::transform::{FaceUp, SetupTransformInfo};
    use rs_cam_core::dexel_stock::StockCutDirection;
    use rs_cam_core::geo::{BoundingBox3, P3};
    use rs_cam_core::ids::ToolpathId;
    use rs_cam_core::tool::{FlatEndmill, ToolDefinition};
    use rs_cam_core::toolpath::Toolpath;
    use rs_cam_core::trace::toolpath_spans::AnnotatedToolpath;

    use crate::compute::worker::PlaybackToolpath;
    use crate::state::simulation::{SimCheckpoint, SimulationResults};

    use super::carried_group_start_stock;

    fn entry(id: usize, tp: Toolpath, tool: &Arc<ToolDefinition>) -> SimToolpathEntry {
        SimToolpathEntry {
            head: Default::default(),
            id: ToolpathId::from_raw(id),
            name: format!("tp{id}"),
            annotated: Arc::new(AnnotatedToolpath::new(tp)),
            tool: Arc::clone(tool),
            tool_id: rs_cam_core::compute::tool_config::ToolId::from_raw(0),
            flute_count: 2,
            tool_summary: "6mm Flat".into(),
            semantic_trace: None,
            spindle_rpm: None,
            metrics_not_applicable: false,
            drill_op: None,
            operation_config_hash: 0,
        }
    }

    fn cut(x: f64, y: f64, z: f64) -> Toolpath {
        let mut tp = Toolpath::new();
        tp.rapid_to(P3::new(x, y, 25.0));
        tp.feed_to(P3::new(x, y, z), 300.0);
        tp.feed_to(P3::new(x + 6.0, y, z), 600.0);
        tp.rapid_to(P3::new(x + 6.0, y, 25.0));
        tp
    }

    /// S0: the scrub's start stock for a Bottom setup is its carried start
    /// stock mapped to the global frame: the final stock of the Top setup.
    #[test]
    fn the_scrub_resumes_a_bottom_setup_from_the_carried_top_stock() {
        let tool = Arc::new(ToolDefinition::new(
            Box::new(FlatEndmill::new(6.0, 25.0)),
            6.0,
            45.0,
            2,
            ToolMaterial::Carbide,
        ));
        let bbox = BoundingBox3 {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(40.0, 30.0, 20.0),
        };
        let bottom = SetupTransformInfo {
            face_up: FaceUp::Bottom,
            stock_x: 40.0,
            stock_y: 30.0,
            stock_z: 20.0,
            ..SetupTransformInfo::default()
        };
        let req = SimulationRequest {
            groups: vec![
                SimGroupEntry {
                    toolpaths: vec![entry(1, cut(10.0, 8.0, 15.0), &tool)],
                    direction: StockCutDirection::FromTop,
                    local_stock_bbox: None,
                    local_to_global: None,
                    phantom_prior_stock: None,
                    stock_changes: Vec::new(),
                    obstacles: Ok(Default::default()),
                },
                SimGroupEntry {
                    toolpaths: vec![entry(2, cut(25.0, 25.0, 19.0), &tool)],
                    direction: StockCutDirection::FromBottom,
                    local_stock_bbox: Some(bottom.effective_stock_bbox()),
                    local_to_global: Some(bottom),
                    phantom_prior_stock: None,
                    stock_changes: Vec::new(),
                    obstacles: Ok(Default::default()),
                },
            ],
            stock_bbox: bbox,
            stock_top_z: 20.0,
            resolution: 0.5,
            spindle_rpm: 18_000,
            rapid_feed_mm_min: 5_000.0,
            reads: rs_cam_core::compute::simulate::SimReads::Viewer {
                deviation_models: Vec::new(),
            },
            kinematics: None,
        };
        let core = run_simulation(
            &req,
            rs_cam_core::budget::estimate::Admission::unbudgeted(),
            &AtomicBool::new(false),
        )
        .unwrap();
        let playback_data = req
            .groups
            .iter()
            .enumerate()
            .flat_map(|(group, g)| {
                g.toolpaths.iter().map(move |tp| PlaybackToolpath {
                    toolpath: Arc::new(tp.annotated.toolpath.clone()),
                    tool: Arc::clone(&tp.tool),
                    direction: StockCutDirection::FromTop,
                    drill_op: None,
                    group,
                    frame: None,
                    stock_bbox: bbox,
                })
            })
            .collect();
        let results = SimulationResults {
            mesh: Arc::clone(
                &core
                    .display
                    .as_ref()
                    .expect("a GUI run builds the display")
                    .mesh,
            ),
            total_moves: core.total_moves,
            boundaries: core.boundaries.clone(),
            setup_boundaries: Vec::new(),
            checkpoints: core
                .checkpoints
                .iter()
                .enumerate()
                .map(|(i, cp)| SimCheckpoint::new(i, Arc::clone(cp)))
                .collect(),
            selected_toolpaths: None,
            playback_data,
            stock_bbox: bbox,
            cut_trace: None,
            cut_trace_path: None,
            column_grid_cell_mm: 0.5,
            prior_stocks: core.prior_stocks.clone(),
        };

        let start = carried_group_start_stock(&results, 1, &bbox)
            .expect("a carried start")
            .build()
            .expect("a viewer run keeps every stock");
        let top_final = core.checkpoints[0]
            .stock
            .held()
            .expect("a viewer run keeps every stock");
        assert_eq!(start.z_grid.cell_count(), top_final.z_grid.cell_count());
        assert!(
            start
                .z_grid
                .rays()
                .zip(top_final.z_grid.rays())
                .all(|(a, b)| a == b),
            "the Bottom setup's scrub start is the Top setup's final stock"
        );
        // The Top cut is in it: a column on the cut line lost 5 mm.
        let (r, c) = start.z_grid.world_to_cell(13.0, 8.0).unwrap();
        assert!((start.z_grid.ray(r, c)[0].exit - 15.0).abs() < 0.05);
    }
}
