use std::sync::Arc;

use rs_cam_core::session::{
    AdoptHolderCheckArgs, AdoptSimulationArgs, Command, Effects, ForgetResultArgs,
    HolderCheckOutcome,
};

use crate::compute::{ComputeBackend, ComputeError, ComputeMessage, ComputeRequest};
use crate::state::runtime::ToolpathRun;
use crate::state::simulation::{SimulationResults, SimulationRunMeta};
use crate::state::toolpath::{ComputeStatus, StockSource, ToolpathId};

use super::super::AppController;

impl<B: ComputeBackend> AppController<B> {
    /// Fail a toolpath generation at *submit* time — i.e. before the
    /// request ever reaches the compute worker. Every precondition
    /// rejection inside `submit_toolpath_compute` (missing tool, failed
    /// validation, no 3D mesh, no prior simulated stock for rest
    /// machining, a `DerivedRestRegions` boundary whose source is
    /// missing/self-referential/ungenerated/regionless, ...) must funnel
    /// through here.
    ///
    /// Without this, an MCP `generate_toolpath` / `generate_all` caller
    /// hangs forever: `notify_mcp_toolpath_complete` was previously only
    /// invoked from `drain_compute_results`, which only ever runs for
    /// requests that actually made it to the compute worker. A submit-time
    /// early return produced no worker result, so nothing ever drained,
    /// and the MCP oneshot channel was never resolved (confirmed live: an
    /// MCP `generate_toolpath` call sat unresolved for ~9 hours while the
    /// GUI correctly showed the toolpath in `Error` state).
    ///
    /// Sets `rt.run = Failed(msg)` (matching what `drain_compute_results`
    /// does for a compute `Err`) and resolves any pending MCP waiter for
    /// this toolpath with the same error. If no MCP request is pending
    /// (GUI-initiated generate), `notify_mcp_toolpath_complete` is a no-op,
    /// matching existing behavior.
    pub(crate) fn fail_toolpath_submit(&mut self, tp_id: ToolpathId, msg: impl Into<String>) {
        let msg = msg.into();
        let rt = self.state.gui.toolpath_rt_or_default(tp_id);
        rt.run = ToolpathRun::Failed(msg.clone());
        // Keep the core cache in step with `rt.result` — see
        // `forget_core_result`.
        self.forget_core_result(tp_id, Some(msg));
        self.toolpath_completion_landed(tp_id);
    }

    /// A/M11 sibling of [`Self::fail_toolpath_submit`] for the one rejection
    /// that is **not** a failure: a rest op whose upstream simulated stock
    /// does not exist yet. It records `AwaitingPriorStock` rather than
    /// `Error`, so `generate_all`'s fixpoint loop can retry it after a
    /// simulation while genuine failures stay failed, and so it never inflates
    /// the error list an operator or agent has to triage.
    fn block_toolpath_submit(
        &mut self,
        tp_id: ToolpathId,
        block: rs_cam_core::compute::AwaitingPriorStock,
    ) {
        let rt = self.state.gui.toolpath_rt_or_default(tp_id);
        rt.run = ToolpathRun::AwaitingPriorStock(block);
        // Keep the core cache in step with `rt.result` — see
        // `forget_core_result`. Load-bearing for the A/M11 ladder: a
        // blocked op that still had a stale core result would read as
        // "generated" to `PhantomPriorStockScan` and never be offered the
        // phantom prior-stock snapshot that unblocks it.
        self.forget_core_result(tp_id, None);
        self.toolpath_completion_landed(tp_id);
    }

    /// The operation whose simulated stock `tp_id` is waiting on: the nearest
    /// ENABLED toolpath before it in core's carve order, which crosses setups.
    ///
    /// A/M11 defect 1 — the old message named no operation, so the user could
    /// not tell a one-round wait from a four-round one. The distinction the
    /// message must carry is whether that upstream op has itself generated: if
    /// it has not, the wait is at least two rounds (generate it, simulate,
    /// then come back); if it has, one simulation is enough.
    fn prior_stock_blocker(
        &self,
        tp_id: ToolpathId,
        toolpath_name: &str,
    ) -> rs_cam_core::compute::AwaitingPriorStock {
        use rs_cam_core::compute::AwaitingPriorStock;

        if self
            .state
            .session()
            .find_toolpath_config_by_id(tp_id)
            .is_none()
        {
            return AwaitingPriorStock {
                blocking_toolpath_id: None,
                blocking_toolpath_index: None,
                message: format!(
                    "'{toolpath_name}' uses remaining stock (rest machining) but is no \
                     longer in the project."
                ),
            };
        }

        // D11: the stock carries across setups (S0), so the blocker is the
        // nearest ENABLED row in core's carve order: the rows above it in its
        // own setup, then the rows of every earlier setup. Core owns that
        // walk (`carve_order_before`); the snapshot rule reads it too.
        let upstream = self
            .state
            .session()
            .carve_order_before(tp_id)
            .into_iter()
            .rev()
            .find_map(|idx| {
                self.state
                    .session()
                    .toolpath_configs()
                    .get(idx)
                    .filter(|tc| tc.enabled)
                    .map(|tc| (idx, tc))
            });

        let Some((blocker_idx, blocker)) = upstream else {
            return AwaitingPriorStock {
                blocking_toolpath_id: None,
                blocking_toolpath_index: None,
                message: format!(
                    "'{toolpath_name}' uses remaining stock (rest machining) but is the \
                     first enabled operation in the project — no earlier operation, in \
                     this setup or an earlier setup, leaves any stock behind. Set its \
                     stock source to fresh stock, or move it after the operation it is \
                     meant to follow."
                ),
            };
        };

        let blocker_name = blocker.name.clone();
        let blocker_id = blocker.id;
        let blocker_generated = self
            .state
            .gui
            .toolpath_rt
            .get(&blocker_id)
            .is_some_and(|rt| rt.run.is_done());

        let message = if blocker_generated {
            format!(
                "'{toolpath_name}' is waiting on simulated stock after '{blocker_name}' \
                 (index {blocker_idx}). That operation is generated, so ONE simulation \
                 is enough: run a simulation, then regenerate. (Not falling back to \
                 fresh stock.)"
            )
        } else {
            format!(
                "'{toolpath_name}' is waiting on simulated stock after '{blocker_name}' \
                 (index {blocker_idx}), which has not generated yet. The cycle may need \
                 repeating: generate '{blocker_name}', run a simulation, then regenerate \
                 this operation — and if IT feeds a further rest op, again. \
                 `generate_all` with a simulation resolution does the whole ladder in \
                 one call. (Not falling back to fresh stock.)"
            )
        };

        AwaitingPriorStock {
            blocking_toolpath_id: Some(blocker_id),
            blocking_toolpath_index: Some(blocker_idx),
            message,
        }
    }

    /// Drop the CORE-side cached result for `tp_id`, keeping the two result
    /// caches in step when a generation does not produce one.
    ///
    /// Silent when there is nothing cached: "this toolpath has no result"
    /// is the state being established, not a condition to report.
    ///
    /// `Command::ForgetResult` is the `Err`-arm twin of the `AdoptResult`
    /// row the `Ok` arm takes. F096: it goes through
    /// `AppController::apply`, which mirrors the answer. The row moves the
    /// revision of the toolpath it forgets, so the door stamps
    /// `stale_since` on that row. That toolpath has just failed, stopped
    /// or waited; a stamp would make `process_auto_regen` submit it
    /// again. So this method puts the row's previous `stale_since` back.
    /// Another row in `Effects::stale` (a rest result that the core
    /// dropped with it) keeps its stamp.
    ///
    /// The caller ends its borrow of the runtime row before it calls
    /// this method. W1: `refusal` is the refusal text of a failed run, or
    /// `None` for a cancel or a wait; core records it for the run state.
    fn forget_core_result(&mut self, tp_id: ToolpathId, refusal: Option<String>) {
        let Some((tp_index, _)) = self.state.session().find_toolpath_config_by_id(tp_id) else {
            return;
        };
        let stale_before = self
            .state
            .gui
            .toolpath_rt
            .get(&tp_id)
            .and_then(|rt| rt.stale_since);
        let command = Command::ForgetResult(ForgetResultArgs {
            index: tp_index,
            refusal,
        });
        if self.apply(command).is_ok()
            && let Some(rt) = self.state.gui.toolpath_rt.get_mut(&tp_id)
        {
            rt.stale_since = stale_before;
        }
    }

    /// W2c: the run state of `tp_id` when an AUTOMATIC submit skips it,
    /// else `None`.
    ///
    /// The rule is core `skips_automatic_generate` (a disabled op, or a
    /// current finding that refuses generation). The 500 ms sweep
    /// (`process_auto_regen`) and every plan step that is not the plan's
    /// target read it, so an automatic submit gives no toast and records no
    /// refusal for an op that the header already shows as Not ready. An
    /// explicit generate (the plan target: the GUI button, MCP
    /// `generate_toolpath`) does not read it and still refuses with its
    /// reason.
    pub(crate) fn automatic_submit_skip(
        &self,
        tp_id: ToolpathId,
    ) -> Option<rs_cam_core::session::RunState> {
        crate::state::freshness::run_state_of(self.state.session(), &self.state.gui, tp_id)
            .filter(rs_cam_core::session::skips_automatic_generate)
    }

    /// Submit one toolpath generation to the compute lane.
    ///
    /// WP11b: this used to resolve every generation input itself — the
    /// model geometry, the setup transform, the heights, the boundary
    /// regions, the prior stock, the reference tools, the machine envelope
    /// — and ship 27 fields to the worker. That was a second assembly of
    /// what `ProjectSession::resolve_generation_inputs` already produces
    /// (tracker row N12), and the two answered differently on eight counts.
    ///
    /// The submit now runs core's step (i), `ProjectSession::start`, ON THE
    /// FRAME LOOP, and ships what it hands back. What stays here is what is
    /// genuinely the GUI's: the notifications, the runtime row, and the two
    /// refusals whose OUTCOME differs from a plain error — a missing tool,
    /// and a rest operation still waiting on simulated stock.
    pub(crate) fn submit_toolpath_compute(&mut self, tp_id: ToolpathId) {
        let Some((tp_idx, tc)) = self.state.session().find_toolpath_config_by_id(tp_id) else {
            self.fail_toolpath_submit(tp_id, "Toolpath config not found".to_owned());
            return;
        };

        let toolpath_name = tc.name.clone();
        let stock_source = tc.stock_source;
        let tool_id = tc.tool_id;
        let operation = tc.operation.clone();

        // R2: an op with no tool refuses with its state and the fix, the
        // text of core `SessionError::NoTool`.
        if let Some(state) = self.state.session().no_tool_state(tp_idx) {
            let msg = format!("{state}. {}", rs_cam_core::session::CHOOSE_A_TOOL_FIX);
            self.push_notification(
                format!("Cannot generate: {msg}"),
                super::super::Severity::Warning,
            );
            self.fail_toolpath_submit(tp_id, msg);
            return;
        }
        if !self
            .state
            .session()
            .tools()
            .iter()
            .any(|t| Some(t.id) == tool_id)
        {
            self.push_notification(
                "Cannot generate: the tool of this toolpath is not in the project".into(),
                super::super::Severity::Warning,
            );
            self.fail_toolpath_submit(
                tp_id,
                "The tool of this toolpath is not in the project".to_owned(),
            );
            return;
        }

        // Run validation
        {
            let validation = crate::ui::properties::ToolpathValidationContext::from_session(
                self.state.session(),
            );
            if let Some((_, tc)) = self.state.session().find_toolpath_config_by_id(tp_id) {
                let errs = crate::ui::properties::validate_toolpath_config(tc, &validation);
                if !errs.is_empty() {
                    self.fail_toolpath_submit(tp_id, errs.join("; "));
                    return;
                }
            }
        }

        // The two lateral-setup preconditions (no 3D part to register the
        // face against; keep-outs a vertical work plane cannot express).
        //
        // The resolver checks the same thing, through the same method, so
        // this door only decides WHERE the operator reads the refusal: as a
        // toast at submit time rather than as a lane error. The check and
        // both message strings have exactly one owner,
        // `ProjectSession::check_lateral_setup_support`; the end-to-end
        // sentry is `rs_cam_core/tests/lateral_setup_end_to_end.rs`.
        //
        // Scoped so the session borrow ends before `fail_toolpath_submit`
        // takes `&mut self`.
        let lateral_refusal = {
            let session = self.state.session();
            let setup = session
                .list_setups()
                .iter()
                .find(|s| s.toolpath_indices().contains(&tp_idx));
            session
                .check_lateral_setup_support(setup, &operation)
                .err()
                .map(|e| e.to_string())
        };
        if let Some(msg) = lateral_refusal {
            self.push_notification(msg.clone(), super::super::Severity::Warning);
            self.fail_toolpath_submit(tp_id, msg);
            return;
        }

        // A/M11: a rest operation with no simulated snapshot is a SEQUENCING
        // state, not a failure — `generate_all`'s fixpoint retries it, and a
        // failure would stay failed. `start` refuses this case too, but with
        // a plain `OperationFailed`, which the ladder would read as a
        // failure. So this one precondition stays here, ahead of `start`,
        // and it is the only rest/boundary check that does.
        //
        // It now asks whether the snapshot EXISTS. It used to clone the
        // whole dexel grid onto the request; the handle carries the session's
        // own `Arc`.
        if stock_source == StockSource::FromRemainingStock
            && self.state.session().snapshot_is_current(tp_id).is_err()
        {
            // W1: no toast. Blocked is a SEQUENCING state, not an error
            // (A/M11). The row already reads WAIT — `block_toolpath_submit`
            // sets `ComputeStatus::AwaitingPriorStock` and the card derives
            // from that — and the plan reports the whole set once. After R6
            // every GUI and MCP generate runs its ancestors first, so a
            // blocked submit is a state the operator can see, never news.
            let block = self.prior_stock_blocker(tp_id, &toolpath_name);
            self.block_toolpath_submit(tp_id, block);
            return;
        }

        // Update GUI runtime status
        let rt = self.state.gui.toolpath_rt_or_default(tp_id);
        rt.run = ToolpathRun::Computing;
        // "Stale" means "needs a submit" — this submit satisfies it. Leaving
        // the flag set let `process_auto_regen`'s 500ms sweep resubmit the
        // same id while it was still the lane's active job, which the
        // worker's resubmit-cancels-and-requeues rule turned into a
        // deterministic "generation cancelled" for any slow op right after
        // load_project (Back Rough, 2×, 2026-07-07).
        rt.stale_since = None;
        rt.debug_trace = None;
        rt.semantic_trace = None;
        rt.debug_trace_path = None;

        // §22 ruling 3: a FRESH flag per submit. The lane's own flag is set
        // by `submit_toolpath` when a resubmit supersedes the active job and
        // is cleared only by the worker thread, so a flag borrowed from the
        // lane can already read `true` here — and `start` polls its flag.
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let handle = match self.state.start_job(
            rs_cam_core::session::Job::GenerateToolpath(
                rs_cam_core::session::GenerateToolpathArgs { index: tp_idx },
            ),
            &cancel,
        ) {
            Ok(rs_cam_core::session::JobHandle::GenerateToolpath(handle)) => *handle,
            // `start` answers the handle of the row it was handed, so this
            // arm cannot happen. It is spelled out rather than wildcarded
            // so a new `Job` row stops this submit compiling.
            Ok(other) => {
                let message = format!(
                    "the generate submit received the {} row's handle",
                    other.id().wire_name()
                );
                tracing::error!("{message}");
                self.fail_toolpath_submit(tp_id, message);
                return;
            }
            Err(error) => {
                // Every rest and boundary precondition refuses HERE now,
                // with core's own wording. The viz copies of those checks
                // are deleted (§22 ruling 6).
                let message = error.to_string();
                self.push_notification(
                    format!("'{toolpath_name}': {message}"),
                    super::super::Severity::Error,
                );
                self.fail_toolpath_submit(tp_id, message);
                return;
            }
        };

        let submit_outcome = self.compute.submit_toolpath(ComputeRequest {
            handle,
            viz: crate::compute::VizExtras {
                toolpath_id: tp_id,
                cancel,
                artifacts: crate::compute::ArtifactPolicy::from_settings(
                    &self.state.app_settings.diagnostics,
                ),
            },
        });
        // G-REGEN-RACE: if this submit replaced the lane's active job for
        // the same toolpath, the `Cancelled` that job is about to return is
        // OUR doing and a replacement is already queued behind it. Record
        // that so `drain_compute_results` does not read it as the
        // toolpath's outcome. Recorded here rather than inferred later
        // because only the lane, under its own lock, knows which submit
        // won the race.
        //
        // The handle's revision cannot replace this set: `start` moves no
        // revision, so two Generate clicks with no edit between them produce
        // two handles carrying the SAME revision.
        if matches!(
            submit_outcome,
            crate::compute::ToolpathSubmitOutcome::SupersededActive
        ) {
            self.superseded_toolpaths.insert(tp_id);
        }
    }

    /// Take every result the lanes have finished and adopt it.
    ///
    /// One dispatch, one named method per `ComputeMessage` kind. Three of
    /// the six arms already delegated to a named method; SHL-04 finished
    /// the pattern for the other three, which held 610 of this
    /// function's 636 lines inline.
    ///
    /// Each adopt method carries its own revision check. A result that
    /// names a revision the session has moved past is not adopted — see
    /// `compute/CLAUDE.md`, "a result arrives with the revision it was
    /// computed for".
    pub(crate) fn drain_compute_results(&mut self) {
        for message in self.compute.drain_results() {
            match message {
                ComputeMessage::Toolpath(result) => self.adopt_toolpath_result(*result),
                ComputeMessage::Simulation(result) => self.adopt_simulation_result(result),
                ComputeMessage::Collision(result) => self.adopt_collision_result(result),
                ComputeMessage::Reach(result) => {
                    self.handle_reach_map_result(*result);
                }
                ComputeMessage::Job(result) => {
                    self.handle_job_result(*result);
                }
                ComputeMessage::PlanCarve(result) => self.adopt_plan_carve_result(*result),
                ComputeMessage::ScrubStock(result) => self.adopt_scrub_stock(*result),
            }
        }
    }

    /// Send the start stock of a backward scrub to the analysis lane and
    /// open the wait (sim perf, scrub off the UI thread). The frame maps no
    /// stock. A new request raises the generation, so the newest request
    /// wins: the drain drops the answer of an older one.
    pub(crate) fn request_scrub_stock(
        &mut self,
        source: crate::compute::ScrubStockSource,
        start: crate::state::simulation::ScrubStart,
        group: usize,
        resume_move: usize,
    ) {
        let generation = self.next_scrub_generation;
        self.next_scrub_generation = self.next_scrub_generation.saturating_add(1);
        self.compute
            .submit_scrub_stock(crate::compute::ScrubStockRequest { generation, source });
        self.state.simulation.playback.scrub_stock =
            crate::state::simulation::ScrubStock::Waiting(crate::state::simulation::ScrubWait {
                generation,
                start,
                group,
                resume_move,
            });
    }

    /// Adopt one scrub stock answer. Only the answer of the open
    /// generation installs a stock; the drain drops any other. The live
    /// stock fields take the values that the frame gave them before the
    /// scrub moved off the UI thread, so the next forward stamp continues
    /// from the same state.
    fn adopt_scrub_stock(&mut self, result: crate::compute::ScrubStockResult) {
        use crate::state::simulation::ScrubStock;
        let playback = &mut self.state.simulation.playback;
        let ScrubStock::Waiting(wait) = playback.scrub_stock else {
            return;
        };
        if wait.generation != result.generation {
            return;
        }
        playback.scrub_stock = ScrubStock::Ready;
        match result.stock {
            Ok(stock) => {
                playback.live_stock = Some(stock);
                playback.live_sim_move = wait.resume_move;
                playback.live_stock_group = Some(wait.group);
            }
            Err(error) => {
                // The build failed. The view keeps the stock it shows, and
                // the failure holds the target: the frame does not ask again
                // for the same start stock and group, so this logs once.
                tracing::error!("the scrub stock build failed: {error}");
                playback.scrub_stock = ScrubStock::Failed(crate::state::simulation::ScrubFailure {
                    start: wait.start,
                    group: wait.group,
                });
            }
        }
    }

    /// Adopt one toolpath-lane result.
    ///
    /// Revision check: the result carries the revision it was computed
    /// for, and the arms below compare it against the session's current
    /// revision before they write the core result cache or resolve an
    /// MCP waiter.
    fn adopt_toolpath_result(&mut self, result: crate::compute::ComputeResult) {
        let tp_id = result.toolpath_id;
        // WP11b: read before the match below moves `result`.
        let reply_revision = result.revision;
        // Resolve the stable id once, before any runtime row can be created.
        // A setup deletion removes the config and runtime while the lane's
        // terminal message may still be queued. Such a message closes its
        // plan/MCP waiter, but cannot recreate GUI or core state.
        let resolved_tp_index = self
            .state
            .session()
            .find_toolpath_config_by_id(tp_id)
            .map(|(index, _)| index);

        // G-REGEN-RACE — the supersede is not an outcome.
        //
        // The toolpath lane's submit rule is
        // resubmit-cancels-and-requeues, so any second submit
        // of a toolpath that is currently the lane's active job
        // aborts that job and queues the replacement. Both the
        // GUI's `process_auto_regen` sweep and MCP
        // `generate_all` submit through this controller, and
        // after a `load_project` (which marks every toolpath
        // stale) the sweep is guaranteed to have a job in
        // flight 500 ms later — so an agent's `generate_all`
        // superseded its own work and then read the resulting
        // `Cancelled` as a *failure of the toolpath*, reporting
        // "`<name>`: generation cancelled" with `generated: 0`
        // while the replacement it had just queued went on to
        // succeed unobserved.
        //
        // The fix is here, at the one place that turns a lane
        // message into a toolpath outcome: a superseded job has
        // no outcome at all. The toolpath is still `Computing`,
        // no MCP waiter resolves, no `generate_all` bucket
        // moves, and the replacement's own result does all
        // three. A cancel with no supersede behind it — the
        // `cancel_generation` escape hatch, the GUI's cancel
        // button — is untouched and still terminal.
        let expected_supersede = self.superseded_toolpaths.remove(&tp_id);
        let Some(tp_index) = resolved_tp_index else {
            self.toolpath_completion_landed(tp_id);
            return;
        };
        if expected_supersede && matches!(result.result, Err(ComputeError::Cancelled)) {
            // Was a `continue` while this arm sat inside the drain loop.
            // It skipped THIS message only, so the method returns and the
            // loop goes on to the next result exactly as before.
            //
            // A replacement keeps the row `Computing`. A row in another
            // state has none: a restored project took its place
            // (`web_host::stop_work_for_a_restored_project`), so this answer
            // is the last one, and the plan that waits for it must close.
            let replaced = self
                .state
                .gui
                .toolpath_rt
                .get(&tp_id)
                .is_some_and(|rt| matches!(rt.run, ToolpathRun::Computing));
            if !replaced {
                self.toolpath_completion_landed(tp_id);
            }
            return;
        }
        // An answer for an older revision never takes the place of a
        // current result. An edit empties the core slot, so the two meet
        // only after an undo restored a result while the run went on
        // (`web_host::stop_work_for_a_restored_project`).
        let session = self.state.session();
        if reply_revision.is_some_and(|run| run != session.toolpath_revision_at(tp_index))
            && session.result_at(tp_index).is_some()
        {
            tracing::debug!(toolpath = tp_index, "an old run ended after an undo");
            self.toolpath_completion_landed(tp_id);
            return;
        }
        let rt = self.state.gui.toolpath_rt_or_default(tp_id);
        rt.debug_trace = result.debug_trace.clone();
        rt.semantic_trace = result.semantic_trace.clone();
        rt.debug_trace_path = result.debug_trace_path.clone();
        match result.result {
            Ok(computed) => {
                // W0/D1 handoff: `AdoptResult` now drops the source's
                // Regions consumers through the core walker, so
                // the adopt reports a stale set. `AppController::apply`
                // stamps it (F096).
                // Sync the core-side `session.results` cache so the
                // single point of truth for "this toolpath has a
                // fresh result" is `ProjectSession`, not the
                // viz-side `gui.toolpath_rt`. Without this, the
                // gcode export / load-report paths read stale-empty
                // `session.results[idx]` after Apply (see
                // `planning/F1_RCA.md`).
                // G-LATERESULT (F2.4): the core cache is what
                // `FreshnessState` reads for `Current`, so writing
                // a late result into it is what made an edit
                // silently lose. If an input moved while this job
                // ran, the result is KEPT — `rt.result` below, so
                // the viewport still draws it and the operator
                // does not lose a long 3D generation — but the
                // core slot stays empty, which derives
                // `EditedSince` and puts STALE on every surface
                // F2.2 wired.
                //
                // The auto-regen arm was already safe by a
                // different route: a resubmit supersedes, and
                // G-REGEN-RACE drops the abandoned result before
                // it reaches here. Nothing supersedes on a 3D
                // manual-regen operation, which is why the row
                // names that arm.
                //
                // WP3: the refusal itself lives in core, at
                // `Command::AdoptResult`. This door hands the
                // stamp over and reads the answer; it does not
                // compare revisions of its own any more.
                // Honour the §6.E dual-representation
                // invariant: drill ops carry both the
                // DrillOp payload and the annotated
                // toolpath. The worker already built the
                // DrillOp into `computed.drill_op`;
                // routing it through here so
                // `session.results[idx].drill_op()`
                // returns Some for drill TPs matches the
                // `session.generate_toolpath` production
                // path. Without this, drill_gates on the
                // tool-load report never populate (the
                // gate evaluator reads `result.drill_op()`).
                let op_data = match &computed.drill_op {
                    Some(drill_op_arc) => rs_cam_core::ops::drill_op::OpData::DrillOp(
                        Arc::clone(drill_op_arc),
                        Arc::clone(&computed.annotated),
                    ),
                    None => rs_cam_core::ops::drill_op::OpData::Toolpath(Arc::clone(
                        &computed.annotated,
                    )),
                };
                let core_result = rs_cam_core::session::ToolpathComputeResult {
                    op_data,
                    stats: computed.stats.clone(),
                    // Debug + semantic traces stay viz-side
                    // (Arc'd on `rt.debug_trace` /
                    // `rt.semantic_trace` above). Core readers
                    // currently only consume `annotated.spans`
                    // from `session.results`; bloating the
                    // cache with owned trace copies is wasted
                    // work.
                    debug_trace: None,
                    semantic_trace: None,
                    provenance: rs_cam_core::session::ResultProvenance::Dressed,
                    lineage: Arc::clone(&computed.lineage),
                };
                // WP11b: the revision rides the REPLY,
                // stamped from the handle `start`
                // produced. `None` means a hand-built
                // reply in a test, and reproduces the
                // pre-WP3 accept-when-unstamped arm.
                let revision = match reply_revision {
                    Some(submitted) => submitted,
                    None => self.state.session().toolpath_revision_at(tp_index),
                };
                let adopted = self.apply(rs_cam_core::session::Command::AdoptResult(
                    rs_cam_core::session::AdoptResultArgs {
                        index: tp_index,
                        revision,
                        result: Box::new(core_result),
                    },
                ));
                // On a refusal the core slot stays empty,
                // which derives `EditedSince`. `rt.result`
                // below still keeps the geometry, so the
                // viewport draws it and the operator does
                // not lose a long 3D generation. That is
                // what the deleted viz gate did, and the
                // outcome is the same.
                //
                // Since W0's D1 the `Ok` effects are NOT
                // empty: the source's OUTPUT moved, so the
                // walker drops its Regions consumers and
                // names them here.
                if let Err(e) = adopted {
                    tracing::debug!(toolpath = tp_index, "compute result not adopted: {e}");
                }
                // W1: the viz twin of the Regions rule is not called here
                // (F040 deleted it). It re-derived the rule by hand. The
                // core walker's answer covers it, so the GUI
                // auto-regeneration clock reads the one truth.
                self.state.gui.toolpath_rt_or_default(tp_id).run = ToolpathRun::Done(computed);
            }
            Err(ComputeError::Cancelled) => {
                rt.run = ToolpathRun::Pending;
                self.forget_core_result(tp_id, None);
            }
            Err(ComputeError::OverBudget {
                need_bytes,
                limit_bytes,
            }) => {
                // B3: the memory budget stopped the generation. The row
                // says why, and so does a Warning toast, which MCP
                // `get_notifications` also reads. Never a plain "Cancelled".
                let message =
                    ComputeError::over_budget_message("Generation", need_bytes, limit_bytes);
                rt.run = ToolpathRun::Failed(message.clone());
                self.forget_core_result(tp_id, Some(message.clone()));
                tracing::warn!("{message}");
                self.push_notification(message, super::super::Severity::Warning);
            }
            Err(ComputeError::Message(error)) => {
                rt.run = ToolpathRun::Failed(error.clone());
                // G-STICKYEMPTY: clear the CORE cache too, not
                // just `rt.result`. `Ok` writes both caches
                // (`AdoptResult`, above); a failure used to
                // clear only the viz one, so the previous
                // parameter set's toolpath stayed in
                // `session.results[idx]` — exportable,
                // simulatable, and counted as "generated" by
                // `PhantomPriorStockScan`, which is what
                // withholds a pending rest op's phantom
                // prior-stock snapshot and leaves it unable to
                // regenerate until the project is reloaded.
                self.forget_core_result(tp_id, Some(error));
            }
        }
        self.pending_upload = true;

        // Resolve whoever is waiting on this toolpath — the MCP
        // waiter, the `generate_all` ladder, or neither.
        self.toolpath_completion_landed(tp_id);
    }

    /// Mirror the answer of an accepted `AdoptSimulation` (F115).
    ///
    /// - The view reads the STORED trace back from the session, so the
    ///   viewport and the session share one `Arc`: the modulated trace.
    /// - `AppController::apply` re-points each toolpath that
    ///   `Effects::modulated` names (`mirror_modulated`).
    fn mirror_adopted_simulation(&mut self, effects: &Effects) {
        // Every field is named, so a new `Effects` field must state here
        // whether this door mirrors it.
        let Effects {
            // `AppController::apply` stamped it (F096).
            stale: _,
            // The store leaves the session's simulation `Some`, so the
            // flag is false.
            simulation_cleared: _,
            revision: _,
            created: _,
            selection_dropped: _,
            floor_set: _,
            planned: _,
            // `AppController::apply` read these toolpaths again.
            modulated: _,
            picks_dropped: _,
            feeds_warnings: _,
        } = effects;
        let stored_trace = self
            .state
            .session()
            .simulation_result()
            .and_then(|stored| stored.cut_trace.as_ref())
            .map(Arc::clone);
        if let Some(results) = self.state.simulation.results.as_mut() {
            results.cut_trace = stored_trace;
        }
        self.pending_upload = true;
    }

    /// Adopt one simulation-lane result.
    ///
    /// Epoch rule (G-LATESIM with WP28):
    ///
    /// - A result whose boundaries name a toolpath the session no longer
    ///   holds is discarded before any install. A setup deletion causes it.
    /// - A result stamped with an older epoch, or with no stamp, is stored
    ///   in the view and not adopted by the core, so it reads stale.
    ///   The fixtures inject unstamped results on purpose: a result with
    ///   no submit behind it is stored and reads stale, never current.
    /// - Only a result stamped with the live epoch runs the feed
    ///   modulation, because modulation writes the core result cache.
    ///   The modulation runs inside `Command::AdoptSimulation` (F115).
    fn adopt_simulation_result(
        &mut self,
        result: Result<Box<crate::compute::SimulationResult>, ComputeError>,
    ) {
        match result {
            Ok(simulation) => {
                // WP28 against G-LATESIM. Two different conditions, two
                // different answers:
                //
                // - DISCARD: a boundary names a toolpath the session no
                //   longer holds. A setup deletion removed it while the
                //   result was queued. The setup boundaries, the inspect
                //   lookup and the modulation all key on that id, so the
                //   result cannot be installed. The check runs before any
                //   notification, viewport install or modulation.
                // - STORE STALE: every other result whose stamp is not the
                //   live epoch (a moved epoch, or no stamp at all). A
                //   simulation is minutes of work, so the view keeps it.
                //   The core refuses or skips the adopt below, and the
                //   freshness read derives `EditedSince`.
                if let Some(missing) = simulation.core.boundaries.iter().find(|boundary| {
                    self.state
                        .session()
                        .find_toolpath_config_by_id(boundary.id)
                        .is_none()
                }) {
                    tracing::info!(
                        toolpath = missing.id.raw(),
                        "discarding simulation result: a boundary names a removed toolpath"
                    );
                    // The same closure as a cancelled run: the stamps are
                    // consumed, and the MCP waiter and the plan step close.
                    let _ = (
                        self.state.simulation.submitted_edit_counter.take(),
                        self.state.simulation.submitted_simulation_epoch.take(),
                    );
                    #[cfg(feature = "mcp")]
                    self.notify_mcp_simulation_error(
                        "Simulation discarded: the project removed a simulated toolpath",
                    );
                    self.plan_simulation_landed(
                        crate::controller::generate_all::PlanSimOutcome::Cancelled,
                    );
                    return;
                }
                // Modulation writes the modulated toolpaths into
                // `session.results`, and export reads them. Only a run
                // that answers the live epoch may do that. A stale trace
                // describes motion the operator has left.
                let answers_live_epoch = self.state.simulation.submitted_simulation_epoch
                    == Some(self.state.session().simulation_epoch());
                // N12 item 10 — one simulation state. The GUI
                // simulates on its own lane, so the session never
                // saw this answer and `ProjectSession::start`
                // refused every `FromRemainingStock` operation in
                // the GUI process. The core-typed copy is built
                // HERE, before the view state consumes the fields;
                // the cut trace is attached below, after the
                // modulation post-pass rewrites it.
                let mut adopted = core_simulation_from_lane(&simulation);
                // The GUI run is a viewer run (`SimReads::Viewer`), so it
                // builds the display. A run with no display gives an empty
                // mesh and the empty-mesh notice.
                let (display_mesh, display_deviations) = match simulation.core.display {
                    Some(display) => (display.mesh, display.deviations),
                    None => (
                        Arc::new(rs_cam_core::stock::stock_mesh::StockMesh::empty()),
                        None,
                    ),
                };
                if display_mesh.indices.is_empty() {
                    self.push_notification(
                        "Simulation produced an empty mesh — \
                     try increasing resolution or check stock dimensions"
                            .to_owned(),
                        crate::controller::Severity::Warning,
                    );
                }
                let boundaries = simulation.core.boundaries.clone();

                let setup_boundaries = {
                    let mut sbs = Vec::new();
                    let mut last_setup_id = None;
                    for boundary in &boundaries {
                        let setup_id = self.setup_of_toolpath(boundary.id);
                        if setup_id != last_setup_id {
                            if let Some(setup_id) = setup_id {
                                let setup_name = self
                                    .state
                                    .session()
                                    .list_setups()
                                    .iter()
                                    .find(|s| s.id == setup_id)
                                    .map(|s| s.name.clone())
                                    .unwrap_or_default();
                                sbs.push(crate::state::simulation::SetupBoundary {
                                    setup_id,
                                    setup_name,
                                    start_move: boundary.start_move,
                                });
                            }
                            last_setup_id = setup_id;
                        }
                    }
                    sbs
                };

                let checkpoints: Vec<_> = simulation
                    .core
                    .checkpoints
                    .into_iter()
                    .map(|checkpoint| {
                        crate::state::simulation::SimCheckpoint::new(
                            checkpoint.boundary_index,
                            checkpoint,
                        )
                    })
                    .collect();

                // F.4 — retain the per-toolpath (and phantom)
                // prior-stock snapshots so the submit-time
                // FromRemainingStock gate can look them up by id.
                let prior_stocks = simulation.core.prior_stocks;

                if !simulation.core.rapid_collisions.is_empty() {
                    tracing::warn!(
                        "{} rapid collisions detected",
                        simulation.core.rapid_collisions.len()
                    );
                }
                self.state.simulation.checks.rapid_collisions = simulation.core.rapid_collisions;
                self.state.simulation.checks.rapid_collision_move_indices =
                    simulation.core.rapid_collision_move_indices;
                if !simulation.core.obstacle_collisions.is_empty() {
                    tracing::warn!(
                        "{} obstacle collisions detected",
                        simulation.core.obstacle_collisions.len()
                    );
                }
                self.state.simulation.checks.obstacle_collisions =
                    simulation.core.obstacle_collisions;
                // P22-0c-3: the contact kernel's findings reach the GUI list,
                // the triage and the collision markers.
                self.state.simulation.checks.core_contacts =
                    simulation.core.non_centre_cutting_descents.clone();
                self.state.simulation.checks.flute_contacts =
                    simulation.core.flute_overreach.clone();
                // P22-0c-4: the shank, holder and shoe contacts.
                self.state.simulation.checks.body_contacts = simulation.core.body_contacts.clone();
                // Row 5d: the rapids that the cell cannot decide.
                self.state.simulation.checks.undecided_rapids =
                    simulation.core.undecided_rapids.clone();
                self.state.simulation.checks.thin_wood = simulation.core.thin_wood.clone();

                self.state.simulation.playback.display_deviations = display_deviations;
                self.state.simulation.playback.display_mesh = None;
                self.state.simulation.playback.display_mesh_is_final = false;
                self.state.simulation.playback.display_mesh_move = None;
                self.state.simulation.playback.last_mesh_upload_at = None;
                self.state.simulation.playback.tool_gpu_move = None;
                self.state.simulation.playback.display_mesh_preview = false;
                self.state.simulation.playback.scrub_drag_active = false;

                let stock = self.state.session().stock_config();
                let stock_bbox = rs_cam_core::geo::BoundingBox3 {
                    min: rs_cam_core::geo::P3::new(0.0, 0.0, 0.0),
                    max: rs_cam_core::geo::P3::new(stock.x, stock.y, stock.box_height()),
                };

                self.state.simulation.results = Some(SimulationResults {
                    mesh: display_mesh,
                    total_moves: simulation.core.total_moves,
                    boundaries,
                    setup_boundaries,
                    checkpoints,
                    selected_toolpaths: None,
                    playback_data: simulation.playback_data,
                    stock_bbox,
                    cut_trace: simulation.core.cut_trace,
                    cut_trace_path: simulation.cut_trace_path,
                    column_grid_cell_mm: simulation.core.column_grid_cell_mm,
                    prior_stocks,
                });
                // P22-0c-3 (Q6): the contact markers need the run's boundaries.
                self.set_contact_markers();

                // F-039 / F115 — adaptive feed modulation of the
                // just-completed run (unified load model §10.6, option A).
                // The async worker runs the dexel sim only. Modulation
                // needs session context (material, machine, vendor LUT),
                // so it runs in core, INSIDE `Command::AdoptSimulation`,
                // after the epoch check and before the store: the order
                // `ProjectSession::run_simulation` uses. It stamps
                // `modulation_summaries` onto the trace (the Feeds-tab
                // "operating point" card and the tool-load report read
                // them) and swaps the modulated toolpaths into the core
                // result cache, which G-code export reads
                // (G-MODEXPORT, `tests/modulated_feeds_reach_gcode_g_modexport.rs`).
                //
                // N12 item 10 — the session adopts the simulation the
                // viewport just adopted, so `start` sees the prior stock
                // a `FromRemainingStock` operation needs.
                //
                // D7 (W0c): the run reaches the core only with the epoch
                // the submit door stamped. An UNSTAMPED result adopts
                // nothing: there is no fallback to the live epoch,
                // because "this run answers the project as it stands" is
                // a claim only the submit door can make. The view keeps
                // the result either way; the core stays empty and every
                // reader calls it not current.
                // S7-L12 amendment: the core's number of the run that this
                // adopt stores, so the view can test identity later.
                let mut adopted_core_run = None;
                match self.state.simulation.submitted_simulation_epoch {
                    Some(epoch) => {
                        // The trace: a live run MOVES the view's trace into
                        // the command. The modulation pass rewrites it
                        // through `Arc::make_mut`, which COPIES while a
                        // second `Arc` exists (G-SIMMEM: never copy a
                        // trace), and the view reads the stored trace
                        // back below. A run that does not answer the live
                        // epoch is refused before it modulates, so it
                        // takes a cheap `Arc` clone and the view KEEPS its
                        // trace: the cycle time then reads the run on
                        // screen (machine import during a run, 2026-10-02).
                        let view_trace =
                            self.state.simulation.results.as_mut().and_then(|results| {
                                if answers_live_epoch {
                                    results.cut_trace.take()
                                } else {
                                    results.cut_trace.as_ref().map(Arc::clone)
                                }
                            });
                        adopted.cut_trace = view_trace;
                        let args = AdoptSimulationArgs {
                            result: Box::new(adopted),
                            epoch,
                            // Operator rulings 2026-11-15: the stored feed
                            // modulation switch of the project decides (cap
                            // only by default, as the CLI). Core gates the
                            // pass on the same switch and reads its mode.
                            modulation: self
                                .state
                                .session()
                                .feed_modulation()
                                .mode()
                                .map(|_| crate::state::simulation::FEED_MODULATION),
                        };
                        match self.apply(Command::AdoptSimulation(args)) {
                            Ok(effects) => {
                                adopted_core_run = self.state.session().simulation_run();
                                self.mirror_adopted_simulation(&effects);
                                // G-ROUGHCOV A2: the session copy keeps no
                                // checkpoint (W2-E), so the 3D Rough coverage
                                // is read HERE, once, from the view's
                                // checkpoints, against the session as it now
                                // stands. The view keeps the readings; the
                                // evidence hands them to every triage,
                                // diagnostics and narration call. No stock
                                // is copied or kept for it.
                                let memo = self.state.simulation.results.as_ref().map(|results| {
                                    crate::state::simulation::RoughCoverageMemo::read(
                                        self.state.session(),
                                        results,
                                    )
                                });
                                self.state.simulation.rough_coverage = memo;
                            }
                            // The only refusal is `StaleSimulation`. A live
                            // run cannot meet it: the epoch check above and
                            // this apply run in the same frame. A stale run
                            // kept its trace above.
                            Err(error) => {
                                tracing::warn!("simulation not adopted into the session: {error}");
                            }
                        }
                    }
                    None => tracing::warn!(
                        "simulation not adopted into the session: the run carries no epoch stamp"
                    ),
                }

                let inspect_target = self.state.simulation.debug.pending_inspect_toolpath.take();
                if let Some(move_index) = inspect_target.and_then(|toolpath_id| {
                    self.state
                        .simulation
                        .boundaries()
                        .iter()
                        .find(|boundary| boundary.id == toolpath_id)
                        .map(|boundary| boundary.start_move)
                }) {
                    self.state.simulation.playback.current_move = move_index;
                    self.state.simulation.playback.playing = false;
                } else {
                    // F03: a run ends at its last move, so the stock shows
                    // the result. Play at the end restarts at move 0
                    // (`SimulationState::toggle_playback`).
                    self.state.simulation.playback.current_move =
                        self.state.simulation.total_moves();
                    self.state.simulation.playback.playing = false;
                }

                // M5 (memory programme 2026-10-01): the live stock is
                // LAZY. The adopt does not allocate a dexel grid. The
                // first scrub or playback frame in the Simulation
                // workspace (`app::simulation::update_live_sim`) reads
                // `live_stock_group == None` and asks the analysis lane
                // for the stock in the frame of the group under the
                // playhead: a checkpoint stock or a fresh grid
                // (`request_scrub_stock`). The release also drops an
                // open scrub request. Before, the adopt
                // allocated a full grid here that that first frame
                // always replaced, and a run that nobody scrubbed kept
                // it for nothing.
                //
                // Unclaimed: a previous run's group id would let a
                // lateral group inherit a global-frame stock
                // unchallenged, because the group ORDINAL can match
                // across runs while the frame does not (G-LATERALSCRUB).
                self.state.simulation.playback.release_live_stock();

                // G-LATESIM (F2.10): the counter as it stood at
                // SUBMIT, not now. Stamping the live counter here
                // recorded the run as having been made against every
                // edit that landed while it ran, so an operator who
                // changed a parameter mid-simulation was shown the
                // old run as current evidence — with no "stale" chip,
                // no Readiness warning and no dimmed readout.
                //
                // The result itself is KEPT, exactly as F2.4 keeps a
                // late toolpath result: a simulation is minutes of
                // work, and discarding it would leave the operator
                // with nothing and no way to tell a cancelled run
                // from one that never happened. Stored, and marked
                // not-current.
                let run_epoch = self.state.simulation.submitted_simulation_epoch.take();
                let _ = self.state.simulation.submitted_edit_counter.take();
                // The run keeps the epoch it was submitted at, so a stale
                // reading can name the edits after it (a machine import
                // reads "machine settings changed", not "parameters").
                self.state.simulation.last_run = Some(SimulationRunMeta {
                    epoch: run_epoch,
                    core_run: adopted_core_run,
                });

                self.pending_upload = true;

                // Notify pending MCP simulation request
                #[cfg(feature = "mcp")]
                self.notify_mcp_simulation_complete();
                // W1: if this simulation was the plan's own, the next step
                // can now read the stock it left. Advanced by DIRECT CALL,
                // so no painted frame is needed.
                self.plan_simulation_landed(crate::controller::generate_all::PlanSimOutcome::Done);
            }
            Err(ComputeError::Cancelled) => {
                let _ = (
                    self.state.simulation.submitted_edit_counter.take(),
                    self.state.simulation.submitted_simulation_epoch.take(),
                );
                // M1: the submit released the previous run's view.
                self.note_simulation_did_not_land("cancelled");
                #[cfg(feature = "mcp")]
                self.notify_mcp_simulation_error("Simulation cancelled");
                self.plan_simulation_landed(
                    crate::controller::generate_all::PlanSimOutcome::Cancelled,
                );
            }
            Err(ComputeError::OverBudget {
                need_bytes,
                limit_bytes,
            }) => {
                let _ = (
                    self.state.simulation.submitted_edit_counter.take(),
                    self.state.simulation.submitted_simulation_epoch.take(),
                );
                // B3: the memory budget stopped the run. A Warning, not the
                // plain "cancelled": the operator must see why and what to
                // change. MCP `get_notifications` reads the same toast.
                let message =
                    ComputeError::over_budget_message("Simulation", need_bytes, limit_bytes);
                // M1: the submit released the previous run's view. Posted
                // before the report, which can close the plan.
                self.note_simulation_did_not_land("stopped by the memory budget");
                self.report_simulation_over_budget(message);
            }
            Err(ComputeError::Message(error)) => {
                let _ = (
                    self.state.simulation.submitted_edit_counter.take(),
                    self.state.simulation.submitted_simulation_epoch.take(),
                );
                tracing::error!("Simulation failed: {error}");
                self.push_notification(
                    format!("Simulation failed: {error}"),
                    super::super::Severity::Error,
                );
                // M1: the submit released the previous run's view.
                self.note_simulation_did_not_land("failed");
                #[cfg(feature = "mcp")]
                self.notify_mcp_simulation_error(&error);
                self.plan_simulation_landed(
                    crate::controller::generate_all::PlanSimOutcome::Failed(error),
                );
            }
        }
    }

    /// Report a simulation that the memory budget stopped or refused.
    ///
    /// The ONE path for both: the lane `OverBudget` result above, and the
    /// preflight refusal in `submit_simulation_for_groups` (memory programme
    /// wave 3), which reaches here before the run is submitted. It posts a
    /// Warning toast (MCP `get_notifications` reads it), answers a waiting
    /// MCP `run_simulation`, and closes the plan's simulation step as a
    /// failure that names the cause. It does not touch the submit stamps:
    /// the lane arm takes its own, and a refusal set none.
    pub(crate) fn report_simulation_over_budget(&mut self, message: String) {
        tracing::warn!("{message}");
        self.push_notification(message.clone(), super::super::Severity::Warning);
        #[cfg(feature = "mcp")]
        self.notify_mcp_simulation_error(&message);
        // A failure, not a cancel: `generate_all` names the cause.
        self.plan_simulation_landed(crate::controller::generate_all::PlanSimOutcome::Failed(
            message,
        ));
    }

    /// The memory preflight of a plan, at its start (memory programme wave
    /// 3).
    ///
    /// A plan generates first and simulates later, so its moves are not
    /// known yet. This check uses a LOWER bound of its largest simulation:
    /// the grid at the stored cell, the enabled operations the largest
    /// simulation step covers, the moves of the results held now, and no
    /// trace. When even that does not fit beside the idle baseline at any
    /// display stride, no simulation of the plan can run, so the plan is
    /// refused before it
    /// generates anything. Each simulation step is checked again at its own
    /// submit with its real moves.
    ///
    /// `None` when the plan runs no simulation, when the plan names one
    /// target operation, or when the lower bound fits (with no limit it
    /// always fits).
    pub(crate) fn plan_preflight_refusal(
        &self,
        plan: &crate::controller::generate_all::GenerationPlan,
    ) -> Option<String> {
        use crate::controller::generate_all::PlanStep;

        // A plan for ONE named operation can hold an MCP waiter on that
        // operation, which only a toolpath completion resolves. Its
        // simulation steps meet the preflight at their own submit, which
        // closes the plan through the drain path, so this start check does
        // not refuse it.
        if plan.target.is_some() {
            return None;
        }
        let session = self.state.session();
        let setups = session.list_setups();
        // The last setup position that the largest simulation step covers.
        let mut last_setup: Option<usize> = None;
        for step in &plan.steps {
            let covers = match step {
                PlanStep::SimulateAll => setups.len().checked_sub(1),
                PlanStep::SimulatePrefix { setup, .. } => session
                    .find_setup_by_id(*setup)
                    .map(|(position, _)| position),
                PlanStep::Generate(_) => None,
            };
            last_setup = last_setup.max(covers);
        }
        let last_setup = last_setup?;
        // Sim perf item C: THE plan-start need is core's
        // (`plan_simulation_need`, the boxes of every grid), and the
        // decision is the one preflight, `admit`.
        // The GUI is a viewer surface: its plan need books the display.
        let need = session.plan_simulation_need(
            last_setup,
            rs_cam_core::compute::simulate::SimReadsKind::Viewer,
        );
        rs_cam_core::budget::estimate::admit(&self.compute.memory_room(), &need)
            .err()
            .map(|refusal| {
                refusal.describe(rs_cam_core::budget::estimate::PreflightJob::GenerateAll)
            })
    }

    /// Adopt one collision-lane result.
    ///
    /// Freshness check: the holder-clearance verdict carries no lane
    /// revision. It is stamped with the edit counter the check was
    /// SUBMITTED at (G-HOLDERSTALE, F2.12), so an edit made while the
    /// lane worked withdraws the verdict rather than folding into it.
    ///
    /// Row 47: an answer that lands after such an edit is not shown as an
    /// answer: no count, no marker, and an error for the MCP caller. The
    /// report stays, and the row reads it as out of date.
    fn adopt_collision_result(
        &mut self,
        result: Result<crate::compute::CollisionResult, ComputeError>,
    ) {
        match result {
            Ok(collision) => {
                let count = collision.report.collisions.len();
                let late = self.state.simulation.submitted_collision_epoch
                    != Some(self.state.session().simulation_epoch());
                if late {
                    let text = "The project changed during the check. The holder clearance \
                                answer is out of date. Check again.";
                    tracing::warn!("{text}");
                    #[cfg(feature = "mcp")]
                    self.notify_mcp_collision_error(text);
                    self.push_notification(text.to_owned(), super::super::Severity::Warning);
                } else if count == 0 {
                    tracing::info!("No holder clearance issues detected");
                    self.push_notification(
                        "No holder clearance issues detected".into(),
                        super::super::Severity::Info,
                    );
                } else {
                    let msg = format!(
                        "{} holder clearance issues, min safe stickout: {:.1} mm",
                        count, collision.report.min_safe_stickout
                    );
                    tracing::warn!("{msg}");
                    self.push_notification(msg, super::super::Severity::Warning);
                }
                // Row 6c, S2: the session keeps the answer, so the findings
                // and the export header of every surface hold it.
                self.store_holder_check(
                    Some(collision.toolpath_id),
                    HolderCheckOutcome::of_report(&collision.report),
                );
                self.state.simulation.checks.min_safe_stickout = if count > 0 {
                    Some(collision.report.min_safe_stickout)
                } else {
                    None
                };
                // G-HOLDERSTALE (F2.12): record WHEN this verdict was
                // asked for, from the submit stamp rather than from
                // the live counter, so an edit made while the lane
                // worked is not folded into the record of when the
                // check ran. Same rule F2.10 gave the simulation.
                //
                // The result itself is KEPT and marked not-current,
                // for F2.10's reason: it is still the only evidence
                // there is, and an emptied row cannot be told from
                // one that never ran.
                //
                // A result with NO stamp of its own cannot say when
                // it was measured, so this row keeps `None`, which
                // reads as "Not checked". A holder verdict is a
                // safety claim, and "I do not know when this was
                // measured" is not one to make.
                self.state.simulation.checks.checked_at_epoch =
                    self.state.simulation.submitted_collision_epoch.take();
                // G-HOLDERSCOPE (F2.13): and the population the check
                // covered, from the same submit. A result with no
                // stamp of its own leaves the EMPTY population, which
                // `covers_the_job` refuses — an unstamped verdict
                // cannot claim the job.
                self.state.simulation.checks.checked_scope = self
                    .state
                    .simulation
                    .submitted_collision_scope
                    .take()
                    .unwrap_or_default();
                // Extract MCP response data before moving ownership
                #[cfg(feature = "mcp")]
                let mcp_collision_count = collision.report.collisions.len();
                #[cfg(feature = "mcp")]
                let mcp_min_safe_stickout = collision.report.min_safe_stickout;
                #[cfg(feature = "mcp")]
                let mcp_is_clear = collision.report.is_clear();
                #[cfg(feature = "mcp")]
                let mcp_toolpath_id = collision.toolpath_id;

                // P22-0c-3 (Q6): the zone kind of each holder marker.
                self.collision_zones.clear();
                self.holder_positions.clear();
                if !late {
                    let events = &collision.report.collisions;
                    self.collision_zones
                        .extend(events.iter().map(|event| event.segment.as_str()));
                    self.holder_positions = collision.positions;
                }
                self.state.simulation.checks.collision_report = Some(collision.report);
                self.rebuild_collision_markers();

                // Notify pending MCP collision request. A late answer gave
                // its error above, so no caller waits here.
                #[cfg(feature = "mcp")]
                self.notify_mcp_collision_complete(
                    mcp_toolpath_id,
                    mcp_collision_count,
                    mcp_min_safe_stickout,
                    mcp_is_clear,
                );
            }
            Err(ComputeError::Cancelled) => {
                // The stamp describes a check that produced nothing.
                // Clearing it here keeps it from being read by a
                // later arrival that had no submit of its own.
                self.state.simulation.submitted_collision_epoch = None;
                self.state.simulation.submitted_collision_scope = None;
                self.state.simulation.submitted_collision_stamp = None;
                #[cfg(feature = "mcp")]
                self.notify_mcp_collision_error("Collision check cancelled");
            }
            Err(ComputeError::OverBudget {
                need_bytes,
                limit_bytes,
            }) => {
                self.state.simulation.submitted_collision_epoch = None;
                self.state.simulation.submitted_collision_scope = None;
                self.store_holder_check(None, HolderCheckOutcome::Failed);
                // B3: a budget stop is a Warning that names the cause.
                let message =
                    ComputeError::over_budget_message("Collision check", need_bytes, limit_bytes);
                tracing::warn!("{message}");
                #[cfg(feature = "mcp")]
                self.notify_mcp_collision_error(&message);
                self.push_notification(message, super::super::Severity::Warning);
            }
            Err(ComputeError::Message(error)) => {
                self.state.simulation.submitted_collision_epoch = None;
                self.state.simulation.submitted_collision_scope = None;
                self.store_holder_check(None, HolderCheckOutcome::Failed);
                tracing::error!("Collision check failed: {error}");
                self.push_notification(
                    format!("Collision check failed: {error}"),
                    super::super::Severity::Error,
                );
                #[cfg(feature = "mcp")]
                self.notify_mcp_collision_error(&error);
            }
        }
    }

    /// Give the session the answer of the holder check that was in flight
    /// (row 6c, S2). The submit took the stamp. An answer with no stamp, or
    /// with a stamp that no longer fits the project, is not stored: the
    /// toolpath then reads as not checked. `walked` is the toolpath that the
    /// answer names; an error names none.
    fn store_holder_check(
        &mut self,
        walked: Option<rs_cam_core::ToolpathId>,
        outcome: HolderCheckOutcome,
    ) {
        let Some((toolpath, stamp)) = self.state.simulation.submitted_collision_stamp.take() else {
            tracing::info!("The holder check has no stamp. The session does not store it.");
            return;
        };
        if walked.is_some_and(|walked| walked != toolpath) {
            tracing::info!(
                "The holder check is of another toolpath. The session does not store it."
            );
            return;
        }
        // A late answer is refused (`StaleHolderCheck`); the door logs it.
        self.apply_quietly(Command::AdoptHolderCheck(AdoptHolderCheckArgs {
            toolpath,
            stamp: Box::new(stamp),
            outcome,
        }));
    }

    /// Submit one core `Job` row's work step, and hold the MCP caller's
    /// oneshot until it answers (WP14a).
    ///
    /// The handle already holds every input, so the session stays here and
    /// stays usable: this is what stops the two slow reads blocking the
    /// frame loop.
    #[cfg(feature = "mcp")]
    pub(crate) fn submit_mcp_job(
        &mut self,
        handle: rs_cam_core::session::JobHandle,
        cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
        render: crate::mcp_bridge::McpJobRender,
        response_tx: tokio::sync::oneshot::Sender<crate::mcp_bridge::McpResponse>,
    ) {
        let id = crate::compute::JobRequestId(self.next_job_request_id);
        self.next_job_request_id = self.next_job_request_id.saturating_add(1);
        let Some(pending) = self.pending_mcp.as_mut() else {
            let _ = response_tx.send(crate::mcp_bridge::McpResponse {
                result: Err("MCP compute tracking not initialized".to_owned()),
            });
            return;
        };
        pending.jobs.insert(
            id,
            crate::mcp_bridge::PendingMcpJob {
                sender: response_tx,
                render,
            },
        );
        self.compute
            .submit_job(crate::compute::JobRequest { id, handle, cancel });
    }

    /// Submit one core `Job` row's work step the GUI started for ITSELF
    /// (WP14b).
    ///
    /// The id comes from the same counter `submit_mcp_job` draws from, so
    /// the two maps never key one submit twice. The flag is this submit's
    /// own: a close arm arms it, and the lane's shared FIFO flag is left
    /// alone so an MCP caller's job behind this one survives.
    ///
    /// **This is the ONE stamp site for `AppState::job_run`** (WP24). The
    /// `target` parameter already names the kind and the id is in scope,
    /// so the caller does not need the id back.
    pub(crate) fn submit_gui_job(
        &mut self,
        handle: rs_cam_core::session::JobHandle,
        cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
        target: crate::controller::GuiJobTarget,
    ) {
        let id = crate::compute::JobRequestId(self.next_job_request_id);
        self.next_job_request_id = self.next_job_request_id.saturating_add(1);
        let kind = match &target {
            crate::controller::GuiJobTarget::MultitoolPreview => {
                Some(crate::state::JobRunKind::MultitoolPreview)
            }
            crate::controller::GuiJobTarget::ModelFaces { .. } => {
                Some(crate::state::JobRunKind::ModelFaces)
            }
            crate::controller::GuiJobTarget::ModelPickIndex { .. } => {
                Some(crate::state::JobRunKind::ModelPickIndex)
            }
            // The run book takes no progress row (`GuiJobTarget::RunBook`).
            crate::controller::GuiJobTarget::RunBook { .. } => None,
        };
        if let Some(kind) = kind {
            self.state.job_run = Some(crate::state::JobRun {
                kind,
                job_id: id,
                started_at: std::time::Instant::now(),
                cancel_requested: false,
            });
        }
        self.gui_jobs.insert(
            id,
            crate::controller::PendingGuiJob {
                target,
                cancel: std::sync::Arc::clone(&cancel),
            },
        );
        self.compute
            .submit_job(crate::compute::JobRequest { id, handle, cancel });
    }

    /// Deliver one finished `Job` answer to whoever asked for it.
    ///
    /// There is no adopt step. The read rows touch nothing, so the answer
    /// goes to the requester and the live session is untouched.
    ///
    /// **The GUI map is read FIRST and outside the feature gate.**
    /// `pending_mcp` is `None` in every build launched without `--mcp`,
    /// so a lookup behind the gate would never clear `AppState::job_run`
    /// and the progress row would stay up for good, with every entry point
    /// of a GUI job refused behind it.
    fn handle_job_result(&mut self, result: crate::compute::JobResult) {
        // Destructured here, above the feature gate: the answer is consumed
        // by value, which is what the gate's `needless_pass_by_value` rule
        // asks of a parameter this method takes by value.
        let crate::compute::JobResult { id, answer } = result;
        if let Some(job) = self.gui_jobs.remove(&id) {
            self.deliver_gui_job(&job.target, answer);
            return;
        }
        #[cfg(feature = "mcp")]
        {
            let Some(pending) = self.pending_mcp.as_mut() else {
                return;
            };
            let Some(job) = pending.jobs.remove(&id) else {
                // An answer whose caller went away. Not an error.
                return;
            };
            let reply = crate::mcp_bridge::render_job_answer(&job.render, &answer);
            let _ = job
                .sender
                .send(crate::mcp_bridge::McpResponse { result: Ok(reply) });
        }
        #[cfg(not(feature = "mcp"))]
        {
            // No MCP surface in this build, so nothing else is waiting.
            let _ = id;
            drop(answer);
        }
    }

    /// Land one GUI-started `Job` answer on the view that asked for it.
    ///
    /// `AppState::job_run` clears HERE, on every outcome — the answer, a
    /// cancel and a panic alike. It is the only place a GUI-started job can
    /// clear it, so an early return above this line leaves the progress row
    /// up and every entry point of a GUI job refused behind it.
    fn deliver_gui_job(
        &mut self,
        target: &crate::controller::GuiJobTarget,
        answer: Result<rs_cam_core::session::JobAnswer, crate::compute::ComputeError>,
    ) {
        use rs_cam_core::session::JobAnswer;

        // A run book took no progress row, so its answer clears none: the
        // row may belong to another GUI job that still runs.
        if !matches!(target, crate::controller::GuiJobTarget::RunBook { .. }) {
            self.state.job_run = None;
        }
        match target {
            crate::controller::GuiJobTarget::MultitoolPreview => {
                let result = match answer {
                    Ok(JobAnswer::PreviewTierMap(preview)) => Ok(preview),
                    Ok(other) => Err(format!(
                        "the planner dialog was answered by the {} row",
                        other.id().wire_name()
                    )),
                    Err(error) => Err(error.to_string()),
                };
                self.handle_multitool_preview_result(result);
            }
            crate::controller::GuiJobTarget::ModelFaces { model_id } => {
                let result = match answer {
                    Ok(JobAnswer::BuildModelFaces(_)) => Ok(()),
                    Ok(other) => Err(format!(
                        "the faces job was answered by the {} row",
                        other.id().wire_name()
                    )),
                    Err(error) => Err(error.to_string()),
                };
                self.handle_model_faces_result(*model_id, result);
            }
            crate::controller::GuiJobTarget::ModelPickIndex { model_id } => {
                let result = match answer {
                    Ok(JobAnswer::BuildModelPickIndex(_)) => Ok(()),
                    Ok(other) => Err(format!(
                        "the pick-index job was answered by the {} row",
                        other.id().wire_name()
                    )),
                    Err(error) => Err(error.to_string()),
                };
                self.handle_model_pick_index_result(*model_id, result);
            }
            crate::controller::GuiJobTarget::RunBook { program } => {
                let result = match answer {
                    Ok(JobAnswer::WriteRunBook(written)) => Ok(*written),
                    Ok(other) => Err(format!(
                        "the run book job was answered by the {} row",
                        other.id().wire_name()
                    )),
                    Err(error) => Err(error.to_string()),
                };
                self.handle_run_book_result(program, result);
            }
        }
    }

    /// Land a reach map on the viewport overlay (P5).
    ///
    /// Three outcomes, and they are deliberately not collapsed:
    ///
    /// * A result for a toolpath the overlay is no longer asking about, or
    ///   for a request key the overlay no longer holds, is a stale
    ///   supersede. It is DROPPED, never shown — the operator has already
    ///   moved on, and the sweep has already asked for the new one.
    /// * A cancelled walk is DROPPED too, and it must not clear the key.
    ///   The Reach lane cancels only when a replacement has just been queued,
    ///   so the `Cancelled` is bookkeeping, exactly as G-REGEN-RACE is on the
    ///   toolpath lane. Clearing the key here instead makes the sweep submit a
    ///   third walk that cancels the second, whose `Cancelled` clears the key
    ///   again — a live-lock that never draws an overlay. The one case this
    ///   leaves behind, a lane cancelled with nothing queued behind it, is
    ///   recovered by `process_reach_overlay`'s idle-lane check.
    /// * A real error is kept and shown. A failed measurement must not read
    ///   as a clean part.
    ///
    /// `generation` is bumped only when the map is not the one this overlay
    /// last accepted (`ReachOverlayState::last_map`, NOT the current status —
    /// the scheduler sets `Computing` on submit, so the status never holds a
    /// map to compare against by the time a result lands). The reach memo
    /// returns the same `Arc` for a warm key, so re-selecting a toolpath
    /// rebuilds no GPU buffer.
    fn handle_reach_map_result(&mut self, result: crate::compute::ReachResult) {
        use crate::state::runtime::ReachStatus;

        if self.state.gui.reach_overlay.toolpath != Some(result.toolpath_id) {
            tracing::debug!(
                "Reach map for tp {} dropped — the overlay now follows a different selection",
                result.toolpath_id
            );
            return;
        }
        // The same toolpath can ask a new question: an edit to its tool or
        // its parameters moves the key, and the sweep has already queued the
        // new walk. A result that was sent before that edit answers the old
        // question, so drop it rather than show the previous tool's map.
        if self.state.gui.reach_overlay.key.as_ref() != Some(&result.key) {
            tracing::debug!(
                "Reach map for tp {} dropped — the request key moved after the walk was sent",
                result.toolpath_id
            );
            return;
        }
        let overlay = &mut self.state.gui.reach_overlay;
        match result.result {
            Ok(map) => {
                let is_new_map = overlay
                    .last_map
                    .as_ref()
                    .is_none_or(|held| !Arc::ptr_eq(held, &map));
                if is_new_map {
                    overlay.generation = overlay.generation.saturating_add(1);
                }
                overlay.last_map = Some(Arc::clone(&map));
                overlay.surface = result.surface;
                overlay.status = ReachStatus::Ready(map);
                self.pending_upload = true;
            }
            Err(ComputeError::Cancelled) => {
                tracing::debug!(
                    "Reach map for tp {} was superseded — a replacement walk is queued",
                    result.toolpath_id
                );
            }
            Err(ComputeError::Message(message)) => {
                overlay.surface = None;
                overlay.status = ReachStatus::Failed(message);
                self.pending_upload = true;
            }
            // The Reach lane runs no budget guard, so this arm is for a
            // future guard. A budget stop is a failure the overlay shows.
            Err(error @ ComputeError::OverBudget { .. }) => {
                overlay.surface = None;
                overlay.status = ReachStatus::Failed(error.to_string());
                self.pending_upload = true;
            }
        }
    }

    /// Land a tier-map preview on the planner dialog.
    ///
    /// A result that arrives after the dialog was vetoed is DISCARDED, not
    /// applied to a closed dialog: the operator already said no, and quietly
    /// re-arming the overlay behind them would be the veto failing. The
    /// session was never lent out either way — since WP14b the preview runs
    /// on the `Job` lane over its own handle.
    fn handle_multitool_preview_result(
        &mut self,
        result: Result<Box<rs_cam_core::session::MultitoolPreview>, String>,
    ) {
        let Some(planner) = self.state.multitool_planner.as_mut() else {
            tracing::debug!("Tier-map preview arrived with no planner state — discarded");
            return;
        };
        if !planner.open {
            planner.status = crate::state::multitool_planner::MultitoolPreviewStatus::Idle;
            tracing::debug!("Tier-map preview arrived after the dialog was closed — discarded");
            return;
        }
        match result {
            Ok(preview) => {
                let key = planner.requested_key.take();
                planner.previewed_key = key;
                planner.preview_generation = planner.preview_generation.saturating_add(1);
                planner.status =
                    crate::state::multitool_planner::MultitoolPreviewStatus::Ready(preview);
                self.state.viewport.show_tier_preview = true;
                self.pending_upload = true;
            }
            Err(message) => {
                planner.requested_key = None;
                planner.status =
                    crate::state::multitool_planner::MultitoolPreviewStatus::Failed(message);
            }
        }
    }

    // ── W1: the generation plan ──────────────────────────────────────────

    /// The core plan for `scope`, as this driver's own step list.
    ///
    /// The order is core's, at
    /// [`rs_cam_core::session::generation_plan::plan`]. The driver adds only
    /// two things: it drops the simulation steps when the plan runs no
    /// simulation at all, and it re-resolves each operation's index by id at
    /// submit, because a plan is cancelled by any edit that could move one.
    pub(crate) fn plan_steps(
        &self,
        scope: rs_cam_core::session::generation_plan::Scope,
        with_simulations: bool,
    ) -> Vec<crate::controller::generate_all::PlanStep> {
        use crate::controller::generate_all::PlanStep;
        use rs_cam_core::session::generation_plan::{Step, plan};

        plan(self.state.session(), scope)
            .into_iter()
            .filter_map(|step| match step {
                Step::Simulate { setup, upto } => {
                    with_simulations.then_some(PlanStep::SimulatePrefix { setup, upto })
                }
                Step::Generate { toolpath, .. } => Some(PlanStep::Generate(toolpath)),
            })
            .collect()
    }

    /// Start a `generate_all` from the MCP tool.
    ///
    /// G-RESTRES (operator rulings 2026-09-24): every simulation runs at the
    /// ONE stored project resolution. A `simulation_resolution_mm` SETS that
    /// value (Q3) and the reply says so. A missing one is not refused (Q4):
    /// the stored value is the project's recorded choice. The call refuses
    /// only a stored `Fixed` value coarser than the rest needs, and it never
    /// waits on the GUI confirm (Q5).
    #[cfg(feature = "mcp")]
    pub(crate) fn mcp_start_generate_all(
        &mut self,
        fixpoint: bool,
        simulation_resolution_mm: Option<f64>,
        response_tx: tokio::sync::oneshot::Sender<crate::mcp_bridge::McpResponse>,
        progress_tx: Option<tokio::sync::mpsc::Sender<crate::mcp_bridge::ProgressUpdate>>,
    ) {
        use crate::controller::generate_all::{
            GenerateAllSink, GenerationPlan, PlanStep, ResolutionReport, generate_all_scope,
        };
        use crate::mcp_bridge::McpResponse;
        use rs_cam_core::session::generation_plan::Scope;

        let refuse = |response_tx: tokio::sync::oneshot::Sender<McpResponse>, error: String| {
            let _ = response_tx.send(McpResponse {
                result: Ok(rs_cam_mcp::server::json_str(serde_json::json!({
                    "ok": false,
                    "error": error,
                }))),
            });
        };

        let scope = generate_all_scope(self.state.session().toolpath_configs());

        if scope.enabled.is_empty() {
            let _ = response_tx.send(McpResponse {
                result: Ok(rs_cam_mcp::server::text("No enabled toolpaths to generate")),
            });
            return;
        }

        // Checked before the plan is built: a second plan would strand this
        // caller's oneshot behind the first one's cursor.
        if self.plan_is_busy() {
            refuse(
                response_tx,
                "a generation plan is already running. Poll `generation_status` for its \
                 step, or call `cancel_generation` and try again."
                    .to_owned(),
            );
            return;
        }

        // Q3: an explicit cell SETS the project value.
        let set_by_this_call = if let Some(mm) = simulation_resolution_mm {
            if let Err(error) = self
                .set_simulation_resolution(rs_cam_core::session::SimulationResolution::Fixed(mm))
            {
                refuse(response_tx, error.to_string());
                return;
            }
            true
        } else {
            false
        };

        // Q4/Q5: a stored cell too coarse for the rest is refused here, with
        // the sentence the CLI prints. No modal: an MCP call never waits on a
        // click.
        if fixpoint
            && !scope.rest_op_indices.is_empty()
            && let Some(refusal) = self.state.session().rest_resolution_refusal()
        {
            refuse(
                response_tx,
                format!(
                    "generate_all refused: {refusal} Pass `simulation_resolution_mm` to set \
                     it, or `fixpoint: false` to skip the simulations."
                ),
            );
            return;
        }
        let resolution_report = ResolutionReport::of(self.state.session(), set_by_this_call);

        // Checked before anything is queued: without the slot no individual
        // toolpath waiter can ever be resolved, so starting the run would
        // strand it.
        if self.pending_mcp.is_none() {
            let _ = response_tx.send(McpResponse {
                result: Err("MCP compute tracking not initialized".to_owned()),
            });
            return;
        }

        // U4 (2026-10-01): this call does NOT write `debug_options`. It set
        // `enabled = true` on every enabled toolpath before, and the project
        // file saved that change. An MCP call must not change a saved project
        // setting as a side effect. The generation records the debug and
        // semantic traces anyway (`session::compute::execute_job` builds both
        // recorders unconditionally), so `get_generation_debug_trace` still
        // answers. Only the per-dressup items and the trace artifact file need
        // the operator's own toggle.

        let mut steps = self.plan_steps(Scope::Project, fixpoint);
        // The closing simulation runs at the stored project value, the same
        // one the GUI closes with (G-RESTRES). `fixpoint: false` runs none.
        if fixpoint && !steps.is_empty() {
            steps.push(PlanStep::SimulateAll);
        }

        let mut plan = GenerationPlan::new(
            steps,
            GenerateAllSink::Mcp {
                response_tx,
                progress_tx,
            },
        );
        plan.resolution_report = Some(resolution_report);
        self.start_plan(plan);
    }

    /// Arm a plan and submit its first step.
    ///
    /// Refuses while another plan runs, and reports the refusal on the new
    /// plan's own sink, so an MCP oneshot is never stranded.
    pub(crate) fn start_plan(&mut self, mut plan: crate::controller::generate_all::GenerationPlan) {
        if self.plan.is_some() {
            plan.loop_error = Some("a generation plan was already running".to_owned());
            let summary = plan.completed_summary();
            self.report_plan(plan.sink, &summary);
            return;
        }
        // Memory programme wave 3: a plan whose simulations cannot fit is
        // refused before it generates anything, on its own sink, so an MCP
        // oneshot resolves. The Warning toast carries the whole sentence.
        if let Some(message) = self.plan_preflight_refusal(&plan) {
            tracing::warn!("{message}");
            self.push_notification(message.clone(), super::super::Severity::Warning);
            plan.loop_error = Some(message);
            let summary = plan.completed_summary();
            self.report_plan(plan.sink, &summary);
            return;
        }
        // The discriminator for a mid-plan edit. `mark_edited` is the only
        // writer of `edit_counter`, and the adopt path never calls it, so the
        // plan's own completions cannot cancel it and an operator edit always
        // does.
        plan.edit_counter = self.state.gui.edit_counter;
        self.plan = Some(plan);
        self.pump_plan();
    }

    /// Advance the plan until one step is in flight, or it finishes.
    ///
    /// The plan advances by DIRECT CALL, never by pushing an `AppEvent`.
    /// `self.events` is drained only by `RsCamApp::handle_events` inside
    /// `draw_frame`, so an event-driven handoff waits for a painted frame —
    /// and on a hidden or occluded Wayland surface no frame ever runs. That
    /// was the 137 s dispatch stall. `drain_compute_results` pumps this from
    /// the off-frame pump, which a compositor cannot park.
    fn pump_plan(&mut self) {
        use crate::controller::generate_all::PlanStep;

        enum PumpNext {
            Wait,
            Cancel { simulating: bool },
            Finish,
            Submit(PlanStep),
        }

        if self.plan.as_ref().is_none_or(|plan| plan.pumping) {
            return;
        }
        if let Some(plan) = self.plan.as_mut() {
            plan.pumping = true;
        }
        loop {
            let live = self.state.gui.edit_counter;
            let next = {
                let Some(plan) = self.plan.as_mut() else {
                    break;
                };
                // An operator edit drops results this plan has produced.
                // Cancel; the 500 ms sweep re-plans. Splicing steps into a
                // live cursor is not worth the failure mode.
                if !plan.cancelled && plan.edit_counter != live {
                    plan.cancelled = true;
                    if plan.loop_error.is_none() {
                        plan.loop_error = Some("an edit cancelled the plan".to_owned());
                    }
                }
                if plan.cancelled {
                    if plan.in_flight {
                        PumpNext::Cancel {
                            simulating: plan.on_simulation(),
                        }
                    } else {
                        PumpNext::Finish
                    }
                } else if plan.in_flight {
                    PumpNext::Wait
                } else {
                    match plan.current_step() {
                        None => PumpNext::Finish,
                        Some(step) => {
                            let step = *step;
                            // Set BEFORE the submit: a submit-time refusal
                            // funnels through `toolpath_completion_landed`
                            // and re-enters this driver while `pump_plan` is
                            // on the stack, and the nested
                            // `record_step_outcome` needs a step to close.
                            plan.in_flight = true;
                            PumpNext::Submit(step)
                        }
                    }
                }
            };
            match next {
                PumpNext::Wait => break,
                PumpNext::Cancel { simulating } => {
                    // Not `reset_simulation`: it clears `results`,
                    // `prior_stocks` and playback, which throws away the
                    // snapshots the plan already earned.
                    self.compute
                        .cancel_lane(crate::compute::ComputeLane::Toolpath);
                    if simulating {
                        self.compute
                            .cancel_lane(crate::compute::ComputeLane::Analysis);
                    }
                    break;
                }
                PumpNext::Finish => {
                    self.finish_plan();
                    break;
                }
                PumpNext::Submit(step) => {
                    self.stamp_plan_beat();
                    self.plan_progress_line();
                    self.submit_plan_step(step);
                }
            }
        }
        // `finish_plan` may have taken the plan, so the tail re-borrows
        // rather than holding one across the loop.
        if let Some(plan) = self.plan.as_mut() {
            plan.pumping = false;
        }
    }

    /// Submit the step the cursor names, or record why it submitted nothing.
    fn submit_plan_step(&mut self, step: crate::controller::generate_all::PlanStep) {
        use crate::controller::generate_all::{PlanStep, StepOutcome};

        match step {
            PlanStep::Generate(id) => {
                let Some((index, _)) = self.state.session().find_toolpath_config_by_id(id) else {
                    self.record_step_outcome(StepOutcome::Skipped(format!(
                        "toolpath {} is no longer in the project",
                        id.raw()
                    )));
                    return;
                };
                // The core plan emits a Generate step for every enabled
                // operation in scope, current or not, because the F.4
                // property depends on the step being present. An operation
                // that already holds a CORE result needs no work. The one the
                // operator named is the exception: a single Generate on a
                // current operation still regenerates it, and an MCP
                // `generate_toolpath` turns the debug trace on for exactly
                // that run.
                let target = self.plan.as_ref().and_then(|plan| plan.target);
                // W2c: a step the operator did not name is automatic. A
                // disabled or not-ready op submits nothing: no toast and no
                // recorded refusal. The header already names the issue. The
                // setup joins `blocked_setups`, because the op leaves no
                // result and a later prefix simulation cannot unlock it.
                if target != Some(id)
                    && let Some(state) = self.automatic_submit_skip(id)
                {
                    let setup = self
                        .state
                        .session()
                        .setup_of_toolpath_id(id)
                        .and_then(|position| self.state.session().list_setups().get(position))
                        .map(|setup| setup.id);
                    if let Some(plan) = self.plan.as_mut() {
                        plan.note_not_ready(id);
                        if let Some(setup) = setup {
                            plan.blocked_setups.insert(setup);
                        }
                    }
                    self.record_step_outcome(StepOutcome::Skipped(format!(
                        "it is {}",
                        state.label()
                    )));
                    return;
                }
                if target != Some(id) && self.state.session().result_at(index).is_some() {
                    if let Some(plan) = self.plan.as_mut() {
                        plan.note_already_current();
                    }
                    self.record_step_outcome(StepOutcome::Skipped(
                        "it already holds a current result".to_owned(),
                    ));
                    return;
                }
                self.submit_toolpath_compute(id);
            }
            PlanStep::SimulatePrefix { setup, upto } => {
                // A blocked or failed operation in this setup latches the
                // phantom scan at itself, so a later prefix simulation of the
                // same setup can unlock nothing and is pure cost.
                if self
                    .plan
                    .as_ref()
                    .is_some_and(|plan| plan.blocked_setups.contains(&setup))
                {
                    self.record_step_outcome(StepOutcome::Skipped(format!(
                        "an earlier operation in this setup did not generate, so no \
                         simulation can unlock toolpath {}",
                        upto.raw()
                    )));
                    return;
                }
                let Some((position, _)) = self.state.session().find_setup_by_id(setup) else {
                    self.record_step_outcome(StepOutcome::Skipped(
                        "the setup is no longer in the project".to_owned(),
                    ));
                    return;
                };
                // P2: the step carves the prior stock of `upto` only. It
                // stores no simulation and leaves the view as it is; the
                // closing `SimulateAll` is the one simulation of the plan.
                if self.submit_plan_carve(position, upto) {
                    if let Some(plan) = self.plan.as_mut() {
                        plan.carves += 1;
                    }
                } else {
                    self.record_step_outcome(StepOutcome::Skipped(
                        "there was nothing to carve".to_owned(),
                    ));
                }
            }
            PlanStep::SimulateAll => {
                let moved = self.plan.as_ref().is_some_and(
                    crate::controller::generate_all::GenerationPlan::generated_anything,
                );
                if !moved {
                    self.record_step_outcome(StepOutcome::Skipped(
                        "no operation generated, so the stock did not move".to_owned(),
                    ));
                    return;
                }
                // R1: the closing simulation stores a prefix snapshot, so
                // the next simulation after an edit resumes from it.
                if self.run_simulation_with_all() {
                    if let Some(plan) = self.plan.as_mut() {
                        plan.simulations += 1;
                    }
                } else {
                    self.record_step_outcome(StepOutcome::Skipped(
                        "there was nothing to simulate".to_owned(),
                    ));
                }
            }
        }
    }

    /// Close the step in flight and take the next one.
    fn record_step_outcome(&mut self, outcome: crate::controller::generate_all::StepOutcome) {
        {
            let Some(plan) = self.plan.as_mut() else {
                return;
            };
            if let Some(slot) = plan.outcomes.get_mut(plan.cursor) {
                *slot = outcome;
            }
            plan.in_flight = false;
            plan.cursor += 1;
        }
        self.stamp_plan_beat();
        self.pump_plan();
    }

    /// Release the plan's held resources and report on its sink.
    ///
    /// P2: the plan carve cache serves one plan, so the plan releases it.
    /// One exit path means a plan stopped by an error cannot leak it. R1:
    /// the S5 prefix snapshot stays; the next simulation reads it, and
    /// `SimPrefixCache::take_match` removes it on a hit or a miss.
    fn finish_plan(&mut self) {
        self.compute.clear_plan_carve_cache();
        let Some(plan) = self.plan.take() else {
            return;
        };
        // Stamped after the take, so a reader sees "no plan runs".
        self.stamp_plan_beat();
        let summary = plan.completed_summary();
        self.report_plan(plan.sink, &summary);
    }

    /// Deliver one finished plan's summary.
    #[cfg_attr(
        not(feature = "mcp"),
        expect(
            clippy::needless_pass_by_value,
            reason = "without the `mcp` feature only the GUI arm is left, and it does not consume the sink"
        )
    )]
    fn report_plan(
        &mut self,
        sink: crate::controller::generate_all::GenerateAllSink,
        summary: &crate::controller::generate_all::GenerateAllSummary,
    ) {
        use crate::controller::generate_all::GenerateAllSink;

        match sink {
            GenerateAllSink::Gui => {
                let severity = if summary.failed > 0 || summary.loop_error.is_some() {
                    super::super::Severity::Warning
                } else {
                    super::super::Severity::Info
                };
                let message = crate::controller::generate_all::generate_all_headline(summary);
                self.push_notification(message, severity);
            }
            #[cfg(feature = "mcp")]
            GenerateAllSink::Mcp { response_tx, .. } => {
                let _ = response_tx.send(crate::mcp_bridge::McpResponse {
                    result: Ok(crate::mcp_bridge::build_generate_all_response(summary)),
                });
            }
        }
    }

    /// Stream one progress line to an MCP caller.
    ///
    /// The GUI reads [`Self::generation_plan_progress`] each frame instead.
    /// The five-second status line no longer carries plan progress.
    fn plan_progress_line(&self) {
        #[cfg(feature = "mcp")]
        {
            use crate::controller::generate_all::{Activity, GenerateAllSink};

            let Some(progress) = self.generation_plan_progress() else {
                return;
            };
            let message = match &progress.activity {
                Activity::Generating(_, name) => {
                    format!("Step {}/{}: generating {name}", progress.step, progress.of)
                }
                Activity::Simulating(_, label) => {
                    format!("Step {}/{}: simulating {label}", progress.step, progress.of)
                }
            };
            let Some(plan) = self.plan.as_ref() else {
                return;
            };
            if let GenerateAllSink::Mcp {
                progress_tx: Some(tx),
                ..
            } = &plan.sink
            {
                let _ = tx.try_send(crate::mcp_bridge::ProgressUpdate {
                    message,
                    progress: progress.step.saturating_sub(1) as f64,
                    total: Some(progress.of as f64),
                });
            }
        }
    }

    /// Stop the plan at the end of the step in flight.
    ///
    /// Every later step needs work that will now never happen, so the plan
    /// reports what it completed rather than walking on.
    fn stop_plan(&mut self, reason: String) {
        if let Some(plan) = self.plan.as_mut() {
            plan.cancelled = true;
            if plan.loop_error.is_none() {
                plan.loop_error = Some(reason);
            }
        }
    }

    /// Cancel the plan in flight from a UI control or an MCP call.
    ///
    /// The cancelled step drains as `ComputeError::Cancelled`, `finish_plan`
    /// runs, the S5 memo is released, and the plan reports what it completed.
    pub fn cancel_generation_plan(&mut self) {
        let Some(plan) = self.plan.as_ref() else {
            return;
        };
        let in_flight = plan.in_flight;
        let simulating = plan.on_simulation();
        self.stop_plan("the operator cancelled the plan".to_owned());
        self.compute
            .cancel_lane(crate::compute::ComputeLane::Toolpath);
        if simulating {
            self.compute
                .cancel_lane(crate::compute::ComputeLane::Analysis);
        }
        if !in_flight {
            self.pump_plan();
        }
    }

    /// A toolpath generation reached a terminal state — resolve whoever is
    /// waiting on it.
    ///
    /// Every submit-time rejection and every drained compute result funnels
    /// through here, so the plan cannot miss a completion (the failure that
    /// left an MCP `generate_toolpath` unresolved for ~9 hours).
    fn toolpath_completion_landed(&mut self, tp_id: crate::state::toolpath::ToolpathId) {
        #[cfg(feature = "mcp")]
        self.notify_mcp_toolpath_complete(tp_id);
        self.record_plan_toolpath_completion(tp_id);
    }

    /// Fold one finished toolpath into the plan, and take the next step.
    ///
    /// A `Generate` step closes ONLY when the completion names the cursor's
    /// id. A completion for any other id is foreign — the auto-regen sweep,
    /// a reconciliation resubmit — and leaves the plan alone.
    fn record_plan_toolpath_completion(&mut self, tp_id: crate::state::toolpath::ToolpathId) {
        use crate::controller::generate_all::StepOutcome;

        let closes = self
            .plan
            .as_ref()
            .is_some_and(|plan| plan.in_flight && plan.generate_target() == Some(tp_id));
        if !closes {
            return;
        }

        // Read before the `&mut` borrow below: the plan's error and blocked
        // rows name the operation, and the config is gone from the session on
        // the one path that reports "toolpath runtime not found".
        let located = self
            .state
            .session()
            .find_toolpath_config_by_id(tp_id)
            .map(|(index, tc)| (index, tc.name.clone()));
        // A submit with no config FAILS rather than blocks, so a blocked row
        // always found one. `usize::MAX` is deliberately implausible: it
        // reads as "no index", not as toolpath 0.
        let tp_index = located.as_ref().map_or(usize::MAX, |(index, _)| *index);
        let tp_name = located.map_or_else(|| format!("toolpath {}", tp_id.raw()), |(_, name)| name);
        let rt_status = self
            .state
            .gui
            .toolpath_rt
            .get(&tp_id)
            .map(|rt| (rt.run.result().is_some(), rt.run.status()));
        let setup = self
            .state
            .session()
            .setup_of_toolpath_id(tp_id)
            .and_then(|position| self.state.session().list_setups().get(position))
            .map(|setup| setup.id);

        let mut stop: Option<String> = None;
        let outcome = {
            let Some(plan) = self.plan.as_mut() else {
                return;
            };
            match rt_status {
                Some((true, _)) => {
                    plan.generated += 1;
                    StepOutcome::Done
                }
                // A sequencing block goes in its own bucket and does NOT
                // count as a failure. The plan already ran this operation's
                // own prefix simulation, so the block is terminal for it.
                Some((false, ComputeStatus::AwaitingPriorStock(block))) => {
                    // D4: one row shape for every `awaiting_prior_stock`
                    // array, so the waiting operation and its block cannot
                    // drift apart.
                    plan.blocked
                        .push(crate::controller::generate_all::BlockedRow {
                            toolpath_id: tp_id,
                            toolpath_index: tp_index,
                            name: tp_name,
                            block: block.clone(),
                        });
                    if let Some(setup) = setup {
                        plan.blocked_setups.insert(setup);
                    }
                    StepOutcome::Blocked(block.message)
                }
                Some((false, ComputeStatus::Error(error))) => {
                    plan.failed += 1;
                    plan.errors.push((tp_id.raw(), error.clone()));
                    if let Some(setup) = setup {
                        plan.blocked_setups.insert(setup);
                    }
                    StepOutcome::Failed(error)
                }
                // Roadmap E.4 — "completed cleanly with zero moves" is a
                // config issue (depth/stock/model), not a thrown error.
                Some((false, ComputeStatus::Done)) => {
                    let message = format!(
                        "{tp_name}: completed with no moves — check depth, stock, or model \
                         assignment"
                    );
                    plan.failed += 1;
                    plan.errors.push((tp_id.raw(), message.clone()));
                    if let Some(setup) = setup {
                        plan.blocked_setups.insert(setup);
                    }
                    StepOutcome::Failed(message)
                }
                // A cancel resets the status to `Pending`. A cancelled step
                // stops the plan: the operator or an agent asked for that,
                // and the steps behind it read a stock that never moved.
                Some((false, ComputeStatus::Pending)) => {
                    stop = Some(format!("{tp_name}: the generation was cancelled"));
                    StepOutcome::Cancelled
                }
                Some((false, status @ (ComputeStatus::Computing | ComputeStatus::Disabled))) => {
                    let message = format!("{tp_name}: no result, status={}", status.label());
                    plan.failed += 1;
                    plan.errors.push((tp_id.raw(), message.clone()));
                    StepOutcome::Failed(message)
                }
                None => {
                    let message = format!("{tp_name}: toolpath runtime not found");
                    plan.failed += 1;
                    plan.errors.push((tp_id.raw(), message.clone()));
                    StepOutcome::Failed(message)
                }
            }
        };
        if let Some(reason) = stop {
            self.stop_plan(reason);
        }
        self.record_step_outcome(outcome);
    }

    /// Hook from the simulation drain. Closes the plan's own simulation step.
    ///
    /// A simulation that the plan did not submit — the reconciliation resim,
    /// an operator's own Run Simulation beside a running plan — leaves the
    /// cursor alone: the step in flight is a `Generate` or a carve, so
    /// nothing matches. P2: only the closing `SimulateAll` is a simulation;
    /// a `SimulatePrefix` step closes on its own carve answer
    /// ([`Self::adopt_plan_carve_result`]).
    pub(crate) fn plan_simulation_landed(
        &mut self,
        outcome: crate::controller::generate_all::PlanSimOutcome,
    ) {
        use crate::controller::generate_all::{PlanSimOutcome, StepOutcome};

        let closes = self
            .plan
            .as_ref()
            .is_some_and(|plan| plan.in_flight && plan.on_closing_simulation());
        if !closes {
            return;
        }
        let step = match outcome {
            PlanSimOutcome::Done => StepOutcome::Done,
            PlanSimOutcome::Cancelled => {
                self.stop_plan("the simulation was cancelled".to_owned());
                StepOutcome::Cancelled
            }
            PlanSimOutcome::Failed(error) => {
                self.stop_plan(error.clone());
                StepOutcome::Failed(error)
            }
        };
        self.record_step_outcome(step);
    }

    /// P2: adopt the answer of one plan carve (`ComputeMessage::PlanCarve`).
    ///
    /// It closes the step in flight only when that step is the
    /// `SimulatePrefix` of the same `upto`; any other answer is late and
    /// changes nothing. The stock goes into the session through
    /// `Command::AdoptPlanStock` (F096: `AppController::apply`), which
    /// refuses a record that is not current. The view simulation, the
    /// simulation epoch and the run counter do not move.
    ///
    /// - stored: `Done`;
    /// - no slot: `Skipped`;
    /// - a refused store (the project moved while the carve ran): `Failed`,
    ///   and the plan goes on; the next `Generate` finds no current stock
    ///   and counts it not ready;
    /// - cancelled, over the budget or failed: the plan stops.
    fn adopt_plan_carve_result(&mut self, answer: crate::compute::PlanCarveResult) {
        use crate::controller::generate_all::{PlanStep, StepOutcome};

        let crate::compute::PlanCarveResult { upto, result } = answer;
        let closes = self.plan.as_ref().is_some_and(|plan| {
            plan.in_flight
                && matches!(
                    plan.current_step(),
                    Some(PlanStep::SimulatePrefix { upto: step_upto, .. }) if *step_upto == upto
                )
        });
        if !closes {
            tracing::info!(
                upto = upto.raw(),
                "discarding a plan carve: no plan step waits for it"
            );
            return;
        }
        let step = match result {
            Ok(Some(carve)) => {
                let rs_cam_core::compute::plan_carve::PlanCarve {
                    upto,
                    stock,
                    source,
                    entries_carved,
                    entries_reused,
                } = carve;
                tracing::debug!(
                    upto = upto.raw(),
                    entries_carved,
                    entries_reused,
                    "plan carve finished"
                );
                match self.apply(Command::AdoptPlanStock(
                    rs_cam_core::session::AdoptPlanStockArgs {
                        upto,
                        stock,
                        source,
                    },
                )) {
                    Ok(_effects) => StepOutcome::Done,
                    Err(error) => {
                        tracing::warn!("plan stock not adopted: {error}");
                        StepOutcome::Failed(error.to_string())
                    }
                }
            }
            Ok(None) => StepOutcome::Skipped("there was nothing to carve".to_owned()),
            Err(ComputeError::Cancelled) => {
                self.stop_plan("the plan carve was cancelled".to_owned());
                StepOutcome::Cancelled
            }
            Err(ComputeError::OverBudget {
                need_bytes,
                limit_bytes,
            }) => {
                let message =
                    ComputeError::over_budget_message("Plan carve", need_bytes, limit_bytes);
                self.plan_carve_failed(message);
                return;
            }
            Err(ComputeError::Message(error)) => {
                self.plan_carve_failed(format!("Plan carve failed: {error}"));
                return;
            }
        };
        self.record_step_outcome(step);
    }

    /// P2: a plan carve that the memory budget refused or stopped, or that
    /// failed. The ONE path for the preflight refusal in
    /// `submit_plan_carve` and the lane errors: a Warning toast (MCP
    /// `get_notifications` reads it), then the plan stops and the step
    /// records the cause. With no plan step in flight it only posts the
    /// toast.
    pub(crate) fn plan_carve_failed(&mut self, message: String) {
        use crate::controller::generate_all::{PlanStep, StepOutcome};

        tracing::warn!("{message}");
        self.push_notification(message.clone(), super::super::Severity::Warning);
        let closes = self.plan.as_ref().is_some_and(|plan| {
            plan.in_flight && matches!(plan.current_step(), Some(PlanStep::SimulatePrefix { .. }))
        });
        if !closes {
            return;
        }
        self.stop_plan(message.clone());
        self.record_step_outcome(StepOutcome::Failed(message));
    }

    // ── MCP notification helpers ─────────────────────────────────────
    #[cfg(feature = "mcp")]
    fn notify_mcp_toolpath_complete(&mut self, tp_id: crate::state::toolpath::ToolpathId) {
        use crate::mcp_bridge::McpResponse;
        use rs_cam_mcp::server::json_str;

        if let Some(ref mut pending) = self.pending_mcp {
            // Check individual toolpath request
            if let Some(sender) = pending.toolpath.remove(&tp_id) {
                let rt = self.state.gui.toolpath_rt.get(&tp_id);
                let resp = match rt.and_then(|rt| rt.run.result()) {
                    Some(result) => json_str(serde_json::json!({
                        "id": tp_id.raw(),
                        "move_count": result.stats.move_count,
                        "cutting_distance_mm": result.stats.cutting_distance,
                        "rapid_distance_mm": result.stats.rapid_distance,
                    })),
                    None => {
                        let status = rt.map(|rt| rt.run.status());
                        let status_msg = status
                            .as_ref()
                            .map(|status| match status {
                                ComputeStatus::Error(e) => format!("Error: {e}"),
                                // A/M11: blocked is not failed, and the reply
                                // says which operation it is waiting for.
                                ComputeStatus::AwaitingPriorStock(b) => b.message.clone(),
                                // The only way a drained result reaches this
                                // arm with `Pending` is the cancel path a few
                                // lines above (`Err(ComputeError::Cancelled)`
                                // resets status to `Pending`) — call it out
                                // by name instead of the generic fallback so
                                // an MCP caller waiting on `cancel_generation`
                                // sees an unambiguous outcome.
                                ComputeStatus::Pending => "Generation was cancelled".to_owned(),
                                ComputeStatus::Computing
                                | ComputeStatus::Done
                                | ComputeStatus::Disabled => {
                                    "Toolpath generation produced no result".to_owned()
                                }
                            })
                            .unwrap_or_else(|| "Toolpath not found".to_owned());
                        // W5 item (a) WIRE BREAK: this reply used to omit
                        // `message`, alone among the six sites. The core
                        // struct serialises, so the three keys arrive here
                        // too and the shape cannot drift again.
                        let blocked = status.as_ref().and_then(ComputeStatus::blocked_on);
                        json_str(serde_json::json!({
                            "error": status_msg,
                            "status": status.as_ref().map_or("Pending", ComputeStatus::label),
                            "awaiting_prior_stock": blocked,
                        }))
                    }
                };
                let _ = sender.send(McpResponse { result: Ok(resp) });
            }
        }
    }

    #[cfg(feature = "mcp")]
    fn notify_mcp_simulation_complete(&mut self) {
        use crate::mcp_bridge::McpResponse;
        use rs_cam_mcp::server::json_str;

        if let Some(ref mut pending) = self.pending_mcp
            && let Some(sender) = pending.simulation.take()
        {
            let set_by_this_call = std::mem::take(&mut pending.simulation_set_resolution);
            let mut resp = self.build_mcp_diagnostics();
            // G-RESTRES: the ONE stored cell this run used, and whether the
            // call set it (ruling Q3).
            if let Some(object) = resp.as_object_mut() {
                let report = crate::controller::generate_all::ResolutionReport::of(
                    self.state.session(),
                    set_by_this_call,
                );
                let _ = object.insert(
                    "simulation_resolution".to_owned(),
                    serde_json::to_value(report).unwrap_or(serde_json::Value::Null),
                );
                // Operator ruling 2026-11-15: the feed modulation switch
                // this run used (`off`, `cap_only`, `full`).
                let _ = object.insert(
                    "feed_modulation".to_owned(),
                    serde_json::json!(self.state.session().feed_modulation()),
                );
                // Sim perf item D: the display stride of the run, only when
                // the memory budget made it larger than 1. The source is the
                // one the timeline banner reads (the view's checkpoints), so
                // a run that the session did not adopt states it too.
                if let Some(degrade) = self.shown_display_degrade() {
                    let _ = object.insert(
                        "display_degrade".to_owned(),
                        serde_json::json!({
                            "stride": degrade.stride,
                            "message": degrade.describe(),
                        }),
                    );
                }
            }
            let _ = sender.send(McpResponse {
                result: Ok(json_str(resp)),
            });
        }
    }

    /// The display degrade of the run the view shows: the stride of its
    /// first checkpoint, as the timeline banner reads it
    /// (`ui/sim_timeline.rs`). `None` at stride 1 or with no run.
    #[cfg(any(feature = "mcp", test))]
    pub(crate) fn shown_display_degrade(
        &self,
    ) -> Option<rs_cam_core::stock::stock_mesh::DisplayMeshDegrade> {
        let stride = self
            .state
            .simulation
            .results
            .as_ref()
            .and_then(|results| results.checkpoints.first())
            .map_or(1, |checkpoint| checkpoint.core.display_stride);
        rs_cam_core::stock::stock_mesh::DisplayMeshDegrade::for_stride(stride)
    }

    #[cfg(feature = "mcp")]
    pub(super) fn notify_mcp_simulation_error(&mut self, error: &str) {
        use crate::mcp_bridge::McpResponse;
        use rs_cam_mcp::server::json_str;

        if let Some(ref mut pending) = self.pending_mcp
            && let Some(sender) = pending.simulation.take()
        {
            let _ = sender.send(McpResponse {
                result: Ok(json_str(serde_json::json!({"error": error}))),
            });
        }
    }

    #[cfg(feature = "mcp")]
    fn notify_mcp_collision_complete(
        &mut self,
        toolpath_id: rs_cam_core::ToolpathId,
        collision_count: usize,
        min_safe_stickout: f64,
        is_clear: bool,
    ) {
        use crate::mcp_bridge::McpResponse;
        use rs_cam_mcp::server::json_str;

        // SAFETY: a verdict of another toolpath must not answer this caller.
        if self
            .pending_mcp
            .as_ref()
            .and_then(|pending| pending.collision.as_ref())
            .is_some_and(|check| check.toolpath_id != toolpath_id)
        {
            self.notify_mcp_collision_error("Another collision check replaced this one");
            return;
        }
        let examined = self
            .state
            .session()
            .find_toolpath_config_by_id(toolpath_id)
            .map(|(index, tc)| (index, tc.name.clone()));
        if let Some(ref mut pending) = self.pending_mcp
            && let Some(check) = pending.collision.take()
        {
            let resp = json_str(serde_json::json!({
                "toolpath_index": examined.as_ref().map(|(index, _)| *index),
                "toolpath_name": examined.as_ref().map(|(_, name)| name),
                "collision_count": collision_count,
                "min_safe_stickout_mm": min_safe_stickout,
                "is_clear": is_clear,
            }));
            let _ = check.sender.send(McpResponse { result: Ok(resp) });
        }
    }

    /// Build the MCP `get_diagnostics` JSON.
    ///
    /// **TD3 wave B-5 (`G-RESULTS`).** The per-toolpath rows come from the
    /// core [`rs_cam_core::session::ToolpathDiagnostic`] — the SAME record the
    /// CLI's `project` report publishes — with the GUI-only lane columns
    /// (`toolpath_index`, `status`, `error`, `awaiting_prior_stock`, `stale`)
    /// layered on top. A toolpath with no core diagnostic (not generated,
    /// failed, or awaiting upstream stock) still gets its lane row, because
    /// "cannot yet" is the answer an agent came for.
    ///
    /// The rows used to be hand-built from `gui.toolpath_rt` alone, under a
    /// doc comment claiming `session.results` was "only populated by the
    /// standalone MCP". That stopped being true at `da1b4753`, when
    /// `drain_compute_results` started writing the worker's result through
    /// `ProjectSession::insert_result` (`Command::AdoptResult` since WP3) —
    /// but the read was never moved, so ten
    /// published channels (`op_kind`, `collision_count`,
    /// `rapid_collision_count`, and the seven generation-finding areas) were
    /// absent from the agent-facing wire while the CLI's carried them. An
    /// absent key is strictly worse than a `null`: it cannot say "not
    /// measured" and it cannot say "measured clean" (X-19).
    ///
    /// Sentried by `controller::results_parity_tests`.
    #[cfg(feature = "mcp")]
    pub fn build_mcp_diagnostics(&self) -> serde_json::Value {
        let session = self.state.session();
        let gui = &self.state.gui;

        // One evidence view and one core diagnostics build, shared by the
        // per-toolpath rows, the project totals and the triage block below.
        let evidence = crate::app::mcp::viz_project_evidence(&self.state);
        let core_diagnostics = session.diagnostics_with_evidence(&evidence);
        let core_rows: std::collections::HashMap<rs_cam_core::ToolpathId, serde_json::Value> =
            core_diagnostics
                .per_toolpath
                .iter()
                .filter_map(|d| {
                    serde_json::to_value(d)
                        .ok()
                        .map(|value| (d.toolpath_id, value))
                })
                .collect();

        let mut per_toolpath = Vec::new();
        let mut runtime_errors = Vec::new();
        // A/M11 — sequencing blocks, kept apart from failures.
        let mut awaiting_prior_stock = Vec::new();
        for (index, tc) in session.toolpath_configs().iter().enumerate() {
            let tool_name = session
                .tools()
                .iter()
                .find(|t| Some(t.id) == tc.tool_id)
                .map(|t| t.name.clone())
                .unwrap_or_default();
            if let Some(rt) = gui.toolpath_rt.get(&tc.id) {
                // A/M11: one taxonomy, read through the canonical resolver.
                // `runtime_errors` carries genuine failures ONLY — a disabled
                // op reports `Disabled` and a sequencing block reports
                // `AwaitingPriorStock` on its own channel, so an agent can
                // tell "cannot yet" from "cannot ever" without parsing prose.
                let raw = rt.run.status();
                let status = ComputeStatus::effective(tc.enabled, &raw);
                if let Some(error) = status.error_text() {
                    runtime_errors.push(serde_json::json!({
                        "toolpath_index": index,
                        "toolpath_id": tc.id,
                        "name": tc.name,
                        "error": error,
                    }));
                }
                if let Some(block) = status.blocked_on() {
                    // W5 item (a): one row type for every array site, so the
                    // waiting operation and its block cannot drift apart.
                    awaiting_prior_stock.push(serde_json::json!(crate::mcp_bridge::BlockedRow {
                        toolpath_id: tc.id,
                        toolpath_index: index,
                        name: tc.name.clone(),
                        block: block.clone(),
                    }));
                }
                // Start from the core diagnostic when this toolpath has one,
                // so every channel the CLI publishes is on the wire. The lane
                // columns are written on top afterwards and win on the keys
                // they share, which keeps the pre-B-5 values of those keys
                // byte-identical.
                let mut row = core_rows
                    .get(&tc.id)
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                #[expect(
                    clippy::indexing_slicing,
                    reason = "row is a JSON object — either a serialised `ToolpathDiagnostic` (a struct) or the empty map above."
                )]
                {
                    row["toolpath_index"] = serde_json::json!(index);
                    row["toolpath_id"] = serde_json::json!(tc.id);
                    row["name"] = serde_json::json!(tc.name);
                    row["operation_type"] = serde_json::json!(tc.operation.label());
                    row["tool_name"] = serde_json::json!(tool_name);
                    row["status"] = serde_json::json!(status.label());
                    row["error"] = serde_json::json!(status.error_text());
                    // W5 item (a): the core struct serialises.
                    row["awaiting_prior_stock"] = serde_json::json!(status.blocked_on());
                    row["stale"] = serde_json::json!(rt.stale_since.is_some());
                    if let Some(result) = rt.run.result() {
                        row["move_count"] = serde_json::json!(result.stats.move_count);
                        row["cutting_distance_mm"] =
                            serde_json::json!(result.stats.cutting_distance);
                        row["rapid_distance_mm"] = serde_json::json!(result.stats.rapid_distance);
                    }
                }
                per_toolpath.push(row);
            }
        }

        // F181 / F048: the base object is the serialized core report, so
        // every field of `ProjectDiagnostics` reaches the wire: both named
        // air-cut denominators (LH-1), the four cut-trace figures as `null`
        // when NOT MEASURED (U2) with `cut_metrics_not_measured` naming the
        // reason, the holder pair `collision_count` / `collision_checks_failed`
        // (CMP-14), `rapid_collision_count` and the structured `verdicts`.
        // This surface listed the keys by hand, so `verdicts` never reached
        // the agent and the totals were derived again from the view's trace.
        // The keys below are the viz-only ones: the lane columns on each
        // row, the GUI lane errors, the sequencing blocks and the verdict.
        let mut resp = match serde_json::to_value(&core_diagnostics) {
            Ok(value @ serde_json::Value::Object(_)) => value,
            Ok(other) => {
                return serde_json::json!({
                    "error": format!("the project diagnostics serialised to {other}, not an object"),
                });
            }
            Err(e) => {
                return serde_json::json!({
                    "error": format!("the project diagnostics did not serialise: {e}"),
                });
            }
        };
        #[expect(
            clippy::indexing_slicing,
            reason = "resp is a JSON object (the match above returns otherwise)."
        )]
        {
            resp["per_toolpath"] = serde_json::Value::Array(per_toolpath);
            // S1C S4: THE project verdict, the report that the GUI reads
            // (`mcp_bridge::verdict_report_of`). It replaces the old
            // `ProjectDiagnostics::verdict` ladder.
            let verdict =
                crate::mcp_bridge::verdict_json(&crate::mcp_bridge::verdict_report_of(&self.state));
            resp["verdict"] = verdict["verdict"].clone();
            resp["verdict_line"] = verdict["verdict_line"].clone();
            resp["counts"] = verdict["counts"].clone();
            resp["runtime_errors"] = serde_json::Value::Array(runtime_errors);
            resp["awaiting_prior_stock"] = serde_json::Value::Array(awaiting_prior_stock);
        }
        let trace_measured = core_diagnostics.cut_metrics_not_measured.is_none();

        if let Some(ref sim_results) = self.state.simulation.results
            && let Some(ref ct) = sim_results.cut_trace
        {
            #[expect(
                clippy::indexing_slicing,
                reason = "resp is a known JSON object we just constructed"
            )]
            {
                resp["semantic_summary_count"] = serde_json::json!(ct.semantic_summaries.len());
                resp["hotspot_count"] = serde_json::json!(ct.hotspots.len());
                resp["issue_count"] = serde_json::json!(ct.issues.len());
            }
        }

        // The page-one answer, from the SAME `ProjectSession::simulation_triage`
        // the GUI panel, the CLI report and narration read. An agent asking
        // "what should I act on?" reads `triage.safety` then `triage.actions`
        // and never has to know that `issue_count` above is a different
        // population from `air_cut_issue_count` — which is the confusion the
        // census documented and this field exists to end.
        // B-5: `evidence` and `core_diagnostics` were built once at the top
        // of this function; the triage reuses them instead of rebuilding the
        // project diagnostics a second time.
        let triage = self
            .state
            .session()
            .simulation_triage_with_diagnostics(&evidence, &core_diagnostics);
        #[expect(
            clippy::indexing_slicing,
            reason = "resp is a known JSON object we just constructed."
        )]
        {
            // `Value::Null` is a constant, so the lazy form is the
            // `unnecessary_lazy_evaluations` lint.
            resp["triage"] = serde_json::to_value(&triage).unwrap_or(serde_json::Value::Null);
            // U2: every class-D tally counts cut-trace samples. With no
            // trace the core type holds its `Default` zeros, so each tally
            // goes on the wire as `null` (NOT MEASURED), not 0.
            if !trace_measured
                && let Some(counts) = resp["triage"]
                    .get_mut("counts")
                    .and_then(serde_json::Value::as_object_mut)
            {
                for value in counts.values_mut() {
                    *value = serde_json::Value::Null;
                }
            }
        }

        resp
    }

    #[cfg(feature = "mcp")]
    pub(super) fn notify_mcp_collision_error(&mut self, error: &str) {
        use crate::mcp_bridge::McpResponse;
        use rs_cam_mcp::server::json_str;

        if let Some(ref mut pending) = self.pending_mcp
            && let Some(check) = pending.collision.take()
        {
            let _ = check.sender.send(McpResponse {
                result: Ok(json_str(serde_json::json!({"error": error}))),
            });
        }
    }
}

/// Build the core simulation the session stores from the lane's answer.
///
/// N12 item 10. There is ONE simulation type. The lane's answer holds
/// core's own record, plus the playback stream and the trace artifact
/// path, which are the viewport's own and which core carries no slot for.
///
/// W2-E (memory programme 2026-10-01): the session keeps ONLY the fields a
/// session reader reads. The reader audit found these readers:
/// - `ProjectEvidence::from_simulation` (triage, diagnostics): the
///   boundaries, the rapid collisions and their move indices, the cut trace
///   and `column_grid_cell_mm`.
/// - Remaining-stock generation and `snapshot_is_current`: `prior_stocks` and
///   `prior_stock_sources`.
/// - Export, the tool-load report, diagnose and narration: the
///   cut trace (narration also reads `column_grid_cell_mm`).
///
/// No session reader reads the display mesh, the checkpoints or the
/// per-vertex deviations. G-ROUGHCOV A2: the
/// 3D Rough coverage needs the checkpoint stock, so the drain reads it at
/// adopt from the VIEW's checkpoints (`RoughCoverageMemo::read`) and the
/// evidence carries the readings; the session copy still keeps no
/// checkpoint. The view keeps its
/// own mesh, checkpoints and per-vertex deviations. So the session copy
/// holds an EMPTY mesh, no checkpoints and no deviations. Before W2-E the
/// session shared the mesh and the checkpoint `Arc`s with the view. After
/// `SimulationState::release_for_new_run` dropped the view's handles, the
/// session handles still held the old mesh and checkpoints for the whole
/// new run.
///
/// The function writes every field by name. A new field on the core type
/// does not compile here until someone decides whether the session reads it.
///
/// The `cut_trace` slot is the one field this function does not fill. The
/// caller attaches the trace AFTER the feed-modulation post-pass runs,
/// because that pass rewrites the trace through `Arc::make_mut`. A second
/// `Arc` held at that moment makes `make_mut` copy the trace, and the two
/// surfaces then publish two different traces.
fn core_simulation_from_lane(
    simulation: &crate::compute::SimulationResult,
) -> rs_cam_core::compute::simulate::SimulationResult {
    let core = &simulation.core;
    rs_cam_core::compute::simulate::SimulationResult {
        // The session copy holds no display: the view state holds it.
        display: None,
        total_moves: core.total_moves,
        boundaries: core.boundaries.clone(),
        checkpoints: Vec::new(),
        rapid_collisions: core.rapid_collisions.clone(),
        rapid_collision_move_indices: core.rapid_collision_move_indices.clone(),
        cut_trace: None,
        column_grid_cell_mm: core.column_grid_cell_mm,
        prior_stocks: core.prior_stocks.clone(),
        prior_stock_sources: core.prior_stock_sources.clone(),
        // The display stride of the run (sim perf item D). The session copy
        // holds no display, but the record states how the run built its
        // display meshes, so a session reader and the MCP reply read it.
        display_degrade: core.display_degrade,
        group_starts: core.group_starts.clone(),
        stock_change_volumes: core.stock_change_volumes.clone(),
        obstacle_collisions: core.obstacle_collisions.clone(),
        // G-CENTRECUT: the export door refuses on these.
        non_centre_cutting_descents: core.non_centre_cutting_descents.clone(),
        // K5 ReachFlute: the diagnostics and the export door read these.
        flute_overreach: core.flute_overreach.clone(),
        // P22-0c-4: the holder supersession and the export door read these.
        body_contacts: core.body_contacts.clone(),
        // Row 5d: the diagnostics read these.
        undecided_rapids: core.undecided_rapids.clone(),
        thin_wood: core.thin_wood.clone(),
    }
}
