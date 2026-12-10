#![deny(clippy::indexing_slicing)]

mod events;
#[cfg_attr(
    not(any(test, feature = "mcp")),
    expect(
        unused_imports,
        reason = "only the MCP server and the tests read it, and this build has neither"
    )
)]
pub(crate) use events::pins::PinDrillSync;
pub(crate) use events::pins::{PinDrillBlocker, pin_drill_blocker};
pub mod generate_all;
#[cfg(test)]
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod holder_clearance_scope_g_holderscope;
#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
mod holder_clearance_staleness_g_holderstale;
mod io;
#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: a panic is how a test reports a failure"
)]
#[cfg_attr(
    feature = "mcp",
    expect(
        clippy::panic,
        clippy::indexing_slicing,
        reason = "test code: a panic is how a test reports a failure; the panic and index sites sit in the MCP tests"
    )
)]
mod results_parity_tests;
#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests;
#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::clone_on_ref_ptr,
    clippy::field_reassign_with_default,
    dead_code,
    reason = "test code: a panic is how a test reports a failure; test code accepts the style lints clone_on_ref_ptr, field_reassign_with_default; the module keeps helpers that not every test calls"
)]
mod workflow_tests;

use std::time::Instant;

use crate::compute::{ComputeBackend, ComputeLane, LaneSnapshot, ThreadedComputeBackend};
use crate::error::VizError;
use crate::state::AppState;
use crate::ui::AppEvent;

/// How long a reach-map request may sit in `Computing` over an idle, empty
/// Reach lane before the scheduler treats it as lost and asks again (P5).
///
/// Repo-authored, and chosen only to be far longer than the pump interval and
/// far shorter than an operator's patience. A cold reach walk is one to two
/// seconds on a board-sized terrain, but a walk that is still running holds
/// the lane in `Running`, so this timer never races it.
const REACH_STALL_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// Severity level for user-facing notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// A user-facing notification displayed as a toast overlay.
pub struct Notification {
    pub message: String,
    pub severity: Severity,
    pub created_at: Instant,
    /// How long the toast stays. The controller sets it from
    /// `[general] toast_*_seconds` when it pushes the toast
    /// ([`toast_ttl`]), so a change in File ▸ Preferences applies to the
    /// next toast and not to a toast on screen.
    pub ttl: std::time::Duration,
}

/// The time a toast of `severity` stays on screen under `general`.
///
/// A value that is not a valid duration gives the default of its severity
/// (`rs_cam_core::settings::DEFAULT_TOAST_SECONDS`).
pub fn toast_ttl(
    general: &rs_cam_core::settings::GeneralSettings,
    severity: Severity,
) -> std::time::Duration {
    let [info, warning, error] = rs_cam_core::settings::DEFAULT_TOAST_SECONDS;
    let (seconds, default) = match severity {
        Severity::Info => (general.toast_info_seconds, info),
        Severity::Warning => (general.toast_warning_seconds, warning),
        Severity::Error => (general.toast_error_seconds, error),
    };
    std::time::Duration::try_from_secs_f64(seconds)
        .or_else(|_| std::time::Duration::try_from_secs_f64(default))
        .unwrap_or_default()
}

impl Notification {
    /// Auto-dismiss duration, fixed when the toast was pushed.
    pub fn ttl(&self) -> std::time::Duration {
        self.ttl
    }

    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() >= self.ttl()
    }
}

/// G-D (§4): an interactive project open that the loader refused: the file
/// and the core error, kept typed so the modal lists the retired keys
/// without a parse of the text.
#[derive(Debug)]
pub struct LoadRefusal {
    pub path: std::path::PathBuf,
    pub error: Box<rs_cam_core::session::SessionError>,
}

/// P22-0c-3: one collision marker of the contact kernel.
#[derive(Debug, Clone, Copy)]
struct ContactMarker {
    position: [f32; 3],
    /// The zone kind (`ContactKind::as_str`).
    zone: &'static str,
    /// The run move of the contact, for the playback jump.
    global_move: Option<usize>,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a marker position is drawn in f32, as the holder markers are"
)]
fn to_f32(p: rs_cam_core::geo::P3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

pub struct AppController<B: ComputeBackend = ThreadedComputeBackend> {
    pub state: AppState,
    events: Vec<AppEvent>,
    compute: B,
    pending_upload: bool,
    /// The holder check's collision markers (`CollisionResult::positions`).
    holder_positions: Vec<[f32; 3]>,
    /// P22-0c-3 (Q6): the zone kind of each holder marker, parallel to
    /// `holder_positions` (`ZoneKind::as_str`).
    collision_zones: Vec<&'static str>,
    /// P22-0c-3: the contact kernel's markers of the accepted run (the
    /// core and the flute top): position, zone kind, run move.
    contact_markers: Vec<ContactMarker>,
    /// Every collision marker the viewport draws and picks: the holder
    /// markers, then the contact markers ([`Self::rebuild_collision_markers`]).
    collision_positions: Vec<[f32; 3]>,
    load_warnings: Vec<String>,
    /// The load warnings that came from the pin check of the loader
    /// (`ProjectLoadWarning::AlignmentPinsUnkeyed`). The pin door drops one
    /// when the live pins no longer give it (R5a).
    load_pin_warnings: Vec<String>,
    /// The pin-drill refusals the last GUI synchronisation toasted. A
    /// refusal toasts once, not on every pin edit; the pin section shows
    /// it in place while it stands.
    pin_drill_refusals_toasted: Vec<String>,
    show_load_warnings: bool,
    /// G-D (§4): the last interactive open that the loader refused. The
    /// app draws it as the "Project not opened" modal, not a toast.
    load_refusal: Option<LoadRefusal>,
    status_message: Option<(String, Instant)>,
    notifications: Vec<Notification>,
    /// G-REGEN-RACE: toolpaths whose in-flight generation this controller
    /// has just replaced, and whose `ComputeError::Cancelled` is therefore
    /// still on the wire as bookkeeping rather than as a result.
    ///
    /// A set, not a counter, on purpose: two supersedes of the same
    /// toolpath before the first `Cancelled` drains produce **one**
    /// `Cancelled` (the second submit only re-`retain`s the queued
    /// replacement), so a counter would leak an entry and swallow the next
    /// genuine cancellation. `drain_compute_results` removes the id on
    /// *any* result for that toolpath, so a submit that superseded a job
    /// which had already finished (the one narrow TOCTOU the lane can
    /// produce) self-heals on the very next drain instead of persisting.
    superseded_toolpaths: std::collections::HashSet<crate::state::toolpath::ToolpathId>,
    /// P4.7 — the models whose `build_model_faces` job failed. The faces
    /// sweep (`process_model_faces`) does not submit them again, so a
    /// failure cannot loop.
    pub(crate) failed_face_models: std::collections::BTreeSet<rs_cam_core::ids::ModelId>,
    /// SEL-2 — the models whose `build_model_pick_index` job failed. The
    /// pick-index pump (`process_model_pick_index`) does not submit them
    /// again, so a failure cannot loop.
    pub(crate) failed_pick_index_models: std::collections::BTreeSet<rs_cam_core::ids::ModelId>,
    /// W1 — the in-flight generation plan, from whichever surface started
    /// it. Unconditional on purpose: the GUI's Generate All walks the same
    /// plan the MCP tool does, and `pending_mcp` is `None` outside `--mcp`.
    /// Only [`generate_all::GenerateAllSink`] differs.
    pub(crate) plan: Option<generate_all::GenerationPlan>,
    /// W1/R1 — the one question a plan asks the operator before it starts.
    ///
    /// `Some` means the Simulation panel holds a cell size coarser than the
    /// rest the plan machines needs, and nothing has been submitted. The
    /// answer is [`Self::accept_plan_resolution`] or
    /// [`Self::cancel_plan_resolution`]. This is the ONE place a plan writes
    /// the panel.
    pending_plan_confirm: Option<PlanResolutionConfirm>,
    /// W1/W5 — the cell the MCP server thread reads plan progress from.
    ///
    /// `generation_status` is answered off the frame loop, so a controller
    /// field is unreachable there. `None` outside `--mcp`.
    #[cfg(feature = "mcp")]
    plan_beat: Option<std::sync::Arc<crate::mcp_bridge::PlanBeat>>,
    /// P5 — the reach-map checkbox as this controller last saw it.
    ///
    /// V13: `upload_gpu_data` runs only when `pending_upload` is set, so a
    /// dial that changes what the viewport draws must mark one. Nothing else
    /// watches this checkbox, and the operator can flip it on a frame where
    /// no other input lands.
    reach_overlay_shown: bool,
    /// WP14a — the next [`crate::compute::JobRequestId`] this controller
    /// hands out.
    ///
    /// Monotonic, and it never reuses an id: two `preview_tier_map` calls
    /// can be in flight at once, and a key that recurred would deliver one
    /// caller's answer to the other.
    next_job_request_id: u64,
    /// WP14b — the `Job` submits the GUI made for ITSELF.
    ///
    /// The MCP map (`pending_mcp.jobs`) cannot serve these: it exists
    /// only under `--mcp`, and a GUI-started job must complete in every
    /// build. Both maps draw their keys from `next_job_request_id`, so an
    /// id names one submit on one map.
    pub(crate) gui_jobs: std::collections::HashMap<crate::compute::JobRequestId, PendingGuiJob>,
    /// The generation of the next scrub stock request
    /// (`request_scrub_stock`). It lives here, not on the playback: a
    /// project open replaces the simulation state, and an answer from the
    /// old project must not match a new request.
    next_scrub_generation: u64,
    /// Pending MCP compute operations awaiting async results.
    /// `Some` when MCP mode is enabled, `None` otherwise.
    #[cfg(feature = "mcp")]
    pub pending_mcp: Option<crate::mcp_bridge::PendingMcpCompute>,
}

/// One in-flight `Job` the GUI started for itself (WP14b).
pub(crate) struct PendingGuiJob {
    /// Which view surface is waiting for the answer.
    pub target: GuiJobTarget,
    /// The cancel flag of THIS submit, per §22 ruling 3.
    ///
    /// NOT the lane's flag. The `Job` lane is FIFO and shared, so a
    /// `cancel_lane(ComputeLane::Job)` from a modal would also kill an
    /// MCP caller's in-flight `recommend_clearing_strategy`. A close arm —
    /// and WP24's progress row — arms this flag and leaves the entry in the
    /// map: the job still completes, and the drain is the one place that
    /// clears `AppState::job_run`.
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// The one question a generation plan asks before it starts (R1).
///
/// The Simulation panel holds a pinned cell size COARSER than the rest the
/// plan machines needs, so a plan that ran at the panel's value would carve
/// the rest operations against a snapshot that cannot see what the coarse
/// tool left. The operator decides: take the finer cell, or cancel.
///
/// Nothing is submitted while this is `Some`.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanResolutionConfirm {
    /// The scope the plan will cover once the answer arrives.
    pub scope: rs_cam_core::session::generation_plan::Scope,
    /// The operation the operator named, when this is a single Generate. It
    /// regenerates even when it already holds a result.
    pub target: Option<crate::state::toolpath::ToolpathId>,
    /// The cell size the rest needs, in mm.
    pub required_mm: f64,
    /// The cell size the panel holds, in mm.
    pub panel_mm: f64,
    /// The names of the operations that ask for `required_mm`.
    pub operations: Vec<String>,
    /// The whole question, ready to draw.
    pub message: String,
    /// The label of the button that accepts `required_mm`.
    pub accept_label: String,
}

/// What a GUI-started `Job` answers.
pub(crate) enum GuiJobTarget {
    /// The multi-tool planner dialog's tier-map preview.
    MultitoolPreview,
    /// The flat faces of an STL (geometry selection P4.7): the answer is
    /// in the per-mesh cache; the section and the viewport read it.
    ModelFaces { model_id: rs_cam_core::ids::ModelId },
    /// The ray-pick BVH of a mesh model (SEL-2): the answer is in the pick
    /// table; `LoadedModel::ray_pick` reads it. No draw changes.
    ModelPickIndex { model_id: rs_cam_core::ids::ModelId },
    /// The run book beside the cut file `program` (`write_run_book`). It
    /// takes no progress row: an export can start one while another GUI
    /// job runs, and a notice says when it lands.
    RunBook { program: std::path::PathBuf },
}

impl AppController<ThreadedComputeBackend> {
    pub fn new() -> Self {
        Self::with_backend(ThreadedComputeBackend::new())
    }
}

impl Default for AppController<ThreadedComputeBackend> {
    fn default() -> Self {
        Self::new()
    }
}

impl<B: ComputeBackend> AppController<B> {
    pub fn with_backend(compute: B) -> Self {
        Self {
            state: AppState::new(),
            events: Vec::new(),
            compute,
            pending_upload: false,
            holder_positions: Vec::new(),
            collision_zones: Vec::new(),
            contact_markers: Vec::new(),
            collision_positions: Vec::new(),
            load_warnings: Vec::new(),
            load_pin_warnings: Vec::new(),
            pin_drill_refusals_toasted: Vec::new(),
            show_load_warnings: false,
            load_refusal: None,
            status_message: None,
            notifications: Vec::new(),
            superseded_toolpaths: std::collections::HashSet::new(),
            failed_face_models: std::collections::BTreeSet::new(),
            failed_pick_index_models: std::collections::BTreeSet::new(),
            plan: None,
            pending_plan_confirm: None,
            #[cfg(feature = "mcp")]
            plan_beat: None,
            reach_overlay_shown: true,
            next_job_request_id: 0,
            gui_jobs: std::collections::HashMap::new(),
            next_scrub_generation: 0,
            #[cfg(feature = "mcp")]
            pending_mcp: None,
        }
    }

    /// Completions this controller still owes a **future frame**.
    ///
    /// G-LV.1: the compute drain, `generate_all`'s fixpoint round handoff and
    /// the MCP screenshot pump all live in `RsCamApp::update`, so a non-zero
    /// count is a standing reason to keep repainting. The ladder term is
    /// counted here rather than on `PendingMcpCompute` because a GUI-started
    /// ladder needs those frames just as much and has no MCP slot at all.
    ///
    /// WP14b adds the GUI's own in-flight `Job` submits, and for the same
    /// reason: the planner dialog waits on a drain,
    /// and a build without `--mcp` has no MCP slot to count them.
    #[must_use]
    pub fn awaiting_deferred_completions(&self) -> u64 {
        let ladder =
            u64::from(self.plan.is_some()) + u64::try_from(self.gui_jobs.len()).unwrap_or(u64::MAX);
        #[cfg(feature = "mcp")]
        let ladder = ladder
            + self
                .pending_mcp
                .as_ref()
                .map_or(0, crate::mcp_bridge::PendingMcpCompute::awaiting_gui);
        ladder
    }

    /// Whether a generation plan is among them.
    ///
    /// Keeps its name: `app.rs` feeds it to
    /// [`crate::mcp_bridge::FrameLoopBeat::beat`], and the MCP liveness
    /// report names the same thing.
    #[must_use]
    pub fn awaiting_generate_all(&self) -> bool {
        self.plan.is_some()
    }

    /// Where the plan in flight has got to, or `None` when none runs.
    ///
    /// Derived from the cursor each time it is read, never stored, so a
    /// rename mid-plan reads correctly. W3's Generate All button and W5's
    /// `generation_status` both read this one answer.
    #[must_use]
    pub fn generation_plan_progress(&self) -> Option<generate_all::GenerationPlanProgress> {
        use generate_all::{Activity, GenerationPlanProgress, PlanStep};

        let plan = self.plan.as_ref()?;
        let step = *plan.current_step()?;
        let activity = match step {
            PlanStep::Generate(id) => {
                let name = self
                    .state
                    .session()
                    .find_toolpath_config_by_id(id)
                    .map_or_else(
                        || format!("toolpath {}", id.raw()),
                        |(_, tc)| tc.name.clone(),
                    );
                Activity::Generating(id, name)
            }
            PlanStep::SimulatePrefix { setup, .. } => {
                Activity::Simulating(setup, self.setup_label(setup))
            }
            // The closing simulation covers every setup, so it reports the
            // LAST one's id: that is the last setup it reaches.
            PlanStep::SimulateAll => {
                let last = self
                    .state
                    .session()
                    .list_setups()
                    .last()
                    .map_or(rs_cam_core::ids::SetupId::placeholder(), |s| s.id);
                Activity::Simulating(last, "All setups".to_owned())
            }
        };
        Some(GenerationPlanProgress {
            step: plan.cursor + 1,
            of: plan.steps.len(),
            activity,
            cancellable: true,
        })
    }

    /// The name a setup draws under, or a positional fallback.
    fn setup_label(&self, setup: rs_cam_core::ids::SetupId) -> String {
        self.state.session().find_setup_by_id(setup).map_or_else(
            || format!("Setup {}", setup.raw()),
            |(position, data)| {
                if data.name.is_empty() {
                    format!("Setup {}", position + 1)
                } else {
                    data.name.clone()
                }
            },
        )
    }

    /// The question a plan is waiting on, or `None` when it is waiting on
    /// nothing.
    #[must_use]
    pub fn pending_plan_confirm(&self) -> Option<&PlanResolutionConfirm> {
        self.pending_plan_confirm.as_ref()
    }

    /// Would a new plan be refused right now?
    ///
    /// True while one runs AND while one waits on the resolution question. A
    /// caller that stores a waiter must ask this BEFORE it stores one: a
    /// plan that never starts resolves nothing, which is the failure that
    /// left an MCP `generate_toolpath` unresolved for about nine hours.
    #[must_use]
    pub fn plan_is_busy(&self) -> bool {
        self.plan.is_some() || self.pending_plan_confirm.is_some()
    }

    /// W1/W5 — hand the controller the cell the MCP server thread reads.
    #[cfg(feature = "mcp")]
    pub fn set_plan_beat(&mut self, beat: std::sync::Arc<crate::mcp_bridge::PlanBeat>) {
        self.plan_beat = Some(beat);
    }

    /// Publish the plan's position to the MCP server thread.
    ///
    /// Called on every cursor move and once more when the plan ends, so a
    /// reader that sees `None` knows no plan runs rather than that the
    /// stamp went stale.
    pub(crate) fn stamp_plan_beat(&self) {
        #[cfg(feature = "mcp")]
        if let Some(beat) = self.plan_beat.as_ref() {
            beat.stamp(
                self.generation_plan_progress()
                    .map(|p| crate::mcp_bridge::PlanBeatRow {
                        step: p.step,
                        of: p.of,
                        simulating: p.is_simulating(),
                    }),
            );
        }
    }

    pub fn state(&self) -> &AppState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut AppState {
        &mut self.state
    }

    pub fn state_ref_and_events_mut(&mut self) -> (&AppState, &mut Vec<AppEvent>) {
        (&self.state, &mut self.events)
    }

    pub fn state_and_events_mut(&mut self) -> (&mut AppState, &mut Vec<AppEvent>) {
        (&mut self.state, &mut self.events)
    }

    pub fn events_mut(&mut self) -> &mut Vec<AppEvent> {
        &mut self.events
    }

    pub fn drain_events(&mut self) -> Vec<AppEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn take_pending_upload(&mut self) -> bool {
        std::mem::take(&mut self.pending_upload)
    }

    pub fn set_pending_upload(&mut self) {
        self.pending_upload = true;
    }

    /// Run the work a properties panel raised while it drew.
    ///
    /// WP6. A draw site holds an [`crate::state::AppState`] and applies
    /// its edit through one `Command`. Three things are outside that
    /// command's reach: the GPU upload flag lives here, the pin-drill
    /// synchronisation adds or removes a toolpath, and the viewport's
    /// simulation is cleared through
    /// [`Self::invalidate_simulation`]. The panel raises a flag for
    /// each; this runs them once per frame and clears them.
    ///
    /// R7b added the notes: a panel write owes the operator a notice
    /// (`Effects::picks_dropped_note`), and the notifications live here.
    ///
    /// WP19 added the third. `Effects::simulation_cleared` says the
    /// session dropped its simulation, and the session and the viewport
    /// hold ONE simulation (WP11b, N12 item 10).
    ///
    /// The flags are cleared whether or not the work runs, so a raised
    /// flag costs one pass and not a pass per frame after it.
    pub fn discharge_panel_side_effects(&mut self) {
        let owed = self.state.panel_side_effects.take();
        if owed.upload {
            self.pending_upload = true;
        }
        if owed.pin_drill_sync {
            let _ = self.sync_alignment_pin_drill();
        }
        if owed.invalidate_simulation {
            self.invalidate_simulation();
        }
        for note in owed.notes {
            self.push_notification(note, Severity::Info);
        }
    }

    /// Apply one command, mirror its answer, and return the answer (F096).
    ///
    /// The controller face of [`AppState::apply`]. The state door stamps
    /// `Effects::stale` and raises the simulation flag. This door then
    /// clears the viewport simulation at once, so a reply that reads the
    /// state after the command (an MCP reply, the next event arm) sees
    /// the cleared view. Every controller and MCP write goes through it.
    #[must_use = "a refused command changed nothing; read the answer before you mark the project edited"]
    pub fn apply(
        &mut self,
        command: rs_cam_core::session::Command,
    ) -> Result<rs_cam_core::session::Effects, rs_cam_core::session::SessionError> {
        let effects = self.state.apply(command)?;
        if effects.simulation_cleared {
            // The state door raised the flag. The work runs now, so the
            // frame loop owes nothing for this command.
            self.state.panel_side_effects.invalidate_simulation = false;
            self.invalidate_simulation();
        }
        self.mirror_modulated(&effects.modulated);
        Ok(effects)
    }

    /// Point the view copy of each toolpath in `modulated` at the session
    /// result again (`Effects::modulated`: a feed modulation rewrote the
    /// result, or `SetFeedModulation` with a new value put its dressed
    /// path back). The feed-coloured viewport then draws the feeds that an
    /// export emits. The upload key holds the `Arc` identity of the
    /// toolpath, so the buffer rebuilds.
    fn mirror_modulated(&mut self, modulated: &std::collections::BTreeSet<usize>) {
        if modulated.is_empty() {
            return;
        }
        for &index in modulated {
            let Some(id) = self
                .state
                .session()
                .toolpath_config_at(index)
                .map(|tc| tc.id)
            else {
                continue;
            };
            let Some(annotated) = self
                .state
                .session()
                .result_at(index)
                .map(|result| std::sync::Arc::clone(result.annotated()))
            else {
                continue;
            };
            if let Some(held) = self
                .state
                .gui
                .toolpath_rt
                .get_mut(&id)
                .and_then(|rt| rt.run.result_mut())
            {
                held.annotated = annotated;
            }
        }
        self.pending_upload = true;
    }

    /// Every collision marker the viewport draws and picks: the holder
    /// check's markers, then the contact kernel's (P22-0c-3).
    pub fn collision_positions(&self) -> &[[f32; 3]] {
        &self.collision_positions
    }

    /// P22-0c-3 (operator ruling Q6): the zone kind of collision marker
    /// `index` (`shank`, `holder`, `shoe`, `core`, `flute_top`): the one
    /// chip the marker shows.
    pub fn collision_zone(&self, index: usize) -> Option<&'static str> {
        self.collision_zones.get(index).copied().or_else(|| {
            index
                .checked_sub(self.holder_positions.len())
                .and_then(|i| self.contact_markers.get(i))
                .map(|marker| marker.zone)
        })
    }

    /// The run move of contact marker `index` (an index past the holder
    /// markers), or `None` for a holder marker.
    pub fn contact_marker_move(&self, index: usize) -> Option<usize> {
        index
            .checked_sub(self.holder_positions.len())
            .and_then(|i| self.contact_markers.get(i))
            .and_then(|marker| marker.global_move)
    }

    /// Rebuild the drawn marker list from the holder and contact markers.
    pub(crate) fn rebuild_collision_markers(&mut self) {
        self.collision_positions = self
            .holder_positions
            .iter()
            .copied()
            .chain(self.contact_markers.iter().map(|marker| marker.position))
            .collect();
        self.pending_upload = true;
    }

    /// P22-0c-3: the contact markers of the accepted run, from the contact
    /// kernel's records (the emission frame of each toolpath, as the holder
    /// markers): the core, the flute top and (P22-0c-5) the body contacts.
    pub(crate) fn set_contact_markers(&mut self) {
        let sim = &self.state.simulation;
        let ranges: Vec<_> = sim
            .boundaries()
            .iter()
            .map(crate::state::simulation::ToolpathBoundary::range)
            .collect();
        let locate = |id, local| {
            rs_cam_core::compute::simulate::global_move_of_local(ranges.iter().cloned(), id, local)
        };
        let core = sim.checks.core_contacts.iter().map(|hit| ContactMarker {
            position: to_f32(hit.descent.position),
            zone: rs_cam_core::tool::body::ContactKind::Core.as_str(),
            global_move: locate(hit.toolpath_id, hit.descent.move_index),
        });
        let flute = sim.checks.flute_contacts.iter().map(|hit| ContactMarker {
            position: to_f32(hit.overreach.position),
            zone: rs_cam_core::tool::body::ContactKind::FluteTop.as_str(),
            global_move: locate(hit.toolpath_id, hit.overreach.move_index),
        });
        // P22-0c-5 (P22-0c-4 open Q2, ruling Q6): a body contact (the
        // shank, a holder band, a shoe part) is a marker too; its chip is
        // the zone kind.
        let body = sim.checks.body_contacts.iter().map(|hit| ContactMarker {
            position: to_f32(hit.contact.position),
            zone: hit.contact.zone.as_str(),
            global_move: locate(hit.toolpath_id, hit.contact.move_index),
        });
        let markers: Vec<ContactMarker> = core.chain(flute).chain(body).collect();
        self.contact_markers = markers;
        self.rebuild_collision_markers();
    }

    /// Clear every collision marker.
    pub(crate) fn clear_collision_markers(&mut self) {
        self.holder_positions.clear();
        self.collision_zones.clear();
        self.contact_markers.clear();
        self.rebuild_collision_markers();
    }

    pub fn lane_snapshot(&self, lane: ComputeLane) -> LaneSnapshot {
        self.compute.lane_snapshot(lane)
    }

    pub fn lane_snapshots(&self) -> [LaneSnapshot; 4] {
        self.compute.lane_snapshots()
    }

    /// A/M12: a `Send + Sync` handle onto the toolpath lane, for the embedded
    /// MCP server thread. Lets `cancel_generation` / `generation_status` be
    /// answered without the GUI frame loop.
    pub fn generation_control(&self) -> crate::compute::GenerationControl {
        self.compute.generation_control()
    }

    /// A `Send + Sync` handle onto the memory budget, for the embedded MCP
    /// server thread: `generation_status` reports the budget without the
    /// GUI frame loop.
    pub fn memory_control(&self) -> crate::compute::MemoryControl {
        self.compute.memory_control()
    }

    pub fn load_warnings(&self) -> &[String] {
        &self.load_warnings
    }

    pub fn show_load_warnings(&self) -> bool {
        self.show_load_warnings
    }

    pub fn set_show_load_warnings(&mut self, show: bool) {
        self.show_load_warnings = show;
    }

    /// G-D (§4): the refused open the modal shows, or `None`.
    pub fn load_refusal(&self) -> Option<&LoadRefusal> {
        self.load_refusal.as_ref()
    }

    /// Close the "Project not opened" modal.
    pub fn clear_load_refusal(&mut self) {
        self.load_refusal = None;
    }

    /// The failure of an interactive open of `path`. A load refusal
    /// (`VizError::ProjectLoad`) opens the modal with the structured error;
    /// every other error is a toast, as before.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "pass-through: every other variant keeps its own value (named: VizError::ProjectLoad)"
    )]
    pub fn report_open_error(&mut self, path: &std::path::Path, error: VizError) {
        match error {
            VizError::ProjectLoad(error) => {
                tracing::error!("Failed to load project {}: {error}", path.display());
                self.load_refusal = Some(LoadRefusal {
                    path: path.to_path_buf(),
                    error,
                });
            }
            other => self.push_error(&other),
        }
    }

    /// Push a notification from a VizError (logs via tracing AND shows toast).
    pub fn push_error(&mut self, error: &VizError) {
        tracing::error!("{error}");
        self.notifications.push(Notification {
            message: error.user_message(),
            severity: Severity::Error,
            created_at: Instant::now(),
            ttl: toast_ttl(&self.state.app_settings.general, Severity::Error),
        });
    }

    /// Push a notification with a string message and severity.
    pub fn push_notification(&mut self, message: String, severity: Severity) {
        self.notifications.push(Notification {
            message,
            ttl: toast_ttl(&self.state.app_settings.general, severity),
            severity,
            created_at: Instant::now(),
        });
    }

    /// Push the toast for a synchronous MCP request from the handler's
    /// OUTCOME (G-MCPTOAST, UX-R03-003): `success_message` at Info when the
    /// handler succeeded, the handler's refusal text at Warning when it did
    /// not. Call this AFTER the handler, never before it — the past tense
    /// in the success text is only true once the handler has returned.
    #[cfg(feature = "mcp")]
    pub fn push_mcp_outcome(
        &mut self,
        success_message: String,
        outcome: &crate::mcp_bridge::McpOutcome,
    ) {
        let (message, severity) = outcome.notification(success_message);
        self.push_notification(message, severity);
    }

    /// Get active (non-expired) notifications.
    pub fn active_notifications(&self) -> impl Iterator<Item = &Notification> {
        self.notifications.iter().filter(|n| !n.is_expired())
    }

    /// The WHOLE toast stack, newest last, including entries that have
    /// aged past their TTL but have not yet been collected (F3.5).
    ///
    /// [`Self::active_notifications`] is what the operator can still see;
    /// this is the record of what was pushed. The two differ for at most
    /// one frame in the running app — `gc_notifications` runs once per
    /// frame from `app.rs` — but they differ for as long as you like in a
    /// test, which is the point: a test asserting *what the operator saw*
    /// must not lose the evidence because the assertion ran a second late.
    ///
    /// Read-only. Nothing here removes an entry; only `gc_notifications`
    /// does, and only when it has expired.
    pub fn notifications(&self) -> &[Notification] {
        &self.notifications
    }

    /// Remove expired notifications.
    pub fn gc_notifications(&mut self) {
        self.notifications.retain(|n| !n.is_expired());
    }

    /// Set a temporary status message (auto-expires after 5 seconds).
    pub fn set_status(&mut self, message: String) {
        self.status_message = Some((message, std::time::Instant::now()));
    }

    /// Get the current status message, or None if expired.
    pub fn status_message(&self) -> Option<&str> {
        if let Some((msg, when)) = &self.status_message
            && when.elapsed().as_secs() < 5
        {
            return Some(msg.as_str());
        }
        None
    }

    /// The 500 ms sweep that regenerates what an edit staled.
    ///
    /// W1: it does NOTHING while a plan runs. This is not a corner case; it
    /// happens inside every plan. A source that lands stales its Regions
    /// consumers through the core walker, and those consumers are still
    /// steps in the plan, so the sweep would submit them directly and race
    /// the cursor. The stamps survive the plan, so a genuine leftover is
    /// swept on the next tick.
    pub fn process_auto_regen(&mut self) {
        use crate::state::toolpath::ToolpathId;

        if self.plan.is_some() {
            return;
        }
        let now = std::time::Instant::now();
        // Collect stale toolpath IDs from the GUI runtime overlay.
        let stale_ids: Vec<ToolpathId> = self
            .state
            .gui
            .toolpath_rt
            .iter()
            .filter(|(_, rt)| rt.auto_regen && !rt.locked)
            .filter_map(|(id, rt)| {
                rt.stale_since
                    .filter(|stale_since| now.duration_since(*stale_since).as_millis() > 500)
                    .map(|_| *id)
            })
            .collect();

        let mut count = 0_usize;
        for id in stale_ids {
            if let Some(rt) = self.state.gui.toolpath_rt.get_mut(&id) {
                rt.stale_since = None;
            }
            // W2c: the sweep is an automatic submit. A disabled or not-ready
            // op submits nothing: no toast and no recorded refusal. The
            // header already names the issue. The edit that fixes the
            // inputs stamps `stale_since` again through `Effects.stale`.
            if self.automatic_submit_skip(id).is_some() {
                continue;
            }
            self.submit_toolpath_compute(id);
            count += 1;
        }
        if count > 0 {
            self.push_notification(
                format!("Auto-regenerating {} toolpath(s)", count),
                Severity::Info,
            );
        }
    }

    /// Keep the reach-map overlay pointed at the current selection (P5).
    ///
    /// Runs on every pump beside [`Self::process_auto_regen`], and submits
    /// only when the scheduling key moves. The key is the selected toolpath
    /// plus the reach memo's own key of the resolved request
    /// (`ReachRequestKey`): the mesh identity, the tool shape, the tolerance
    /// and the cell. The sweep resolves the request on each pump and compares
    /// keys, so a tool or parameter edit from ANY surface (the GUI, an MCP
    /// core command, a controller command that does not call `mark_edited`)
    /// resolves a fresh walk, and an unrelated edit resolves none.
    ///
    /// `ProjectSession::reach_map_spec` does no drop-cutter work — it reads
    /// two memoised geometry caches — so resolving one here on each pump is
    /// safe on the UI thread. It answers `None` when the operation is not one
    /// a reach map speaks about, or has no mesh, or has no tool; that clears
    /// the overlay rather than leaving the previous toolpath's answer on
    /// screen.
    ///
    /// No debounce: the memo makes a repeat key free, and the key cannot move
    /// on its own.
    pub fn process_reach_overlay(&mut self) {
        use crate::compute::LaneState;
        use crate::state::runtime::ReachStatus;
        use crate::state::selection::Selection;

        // The checkbox changes what the viewport draws, so a flip owes the
        // next pass an upload even though no buffer moved.
        if self.reach_overlay_shown != self.state.viewport.show_reach_map {
            self.reach_overlay_shown = self.state.viewport.show_reach_map;
            self.pending_upload = true;
        }

        let Selection::Toolpath(id) = *self.state.focus() else {
            if self.state.gui.reach_overlay.toolpath.is_some() {
                self.state.gui.reach_overlay.clear();
                self.pending_upload = true;
            }
            return;
        };

        // Recover a walk that was cancelled with nothing queued behind it —
        // `cancel_all`, or a shutdown that did not happen. The drain drops
        // every `Cancelled` (see `handle_reach_map_result` for why it must),
        // so `Computing` over an idle, empty lane is the one state that would
        // otherwise never resolve. Clearing the key makes the check below
        // submit again.
        //
        // The grace period is load-bearing, not politeness: a backend with no
        // Reach lane — every scripted test double — reports an idle lane the
        // instant after a submit, and an unbounded recovery would then
        // resubmit on every pump for ever.
        //
        // The reverse race is harmless: a result already sent but not yet
        // drained arrives after the resubmit, is accepted because the toolpath
        // still matches, and the resubmitted walk then hits the reach memo and
        // returns the same `Arc`, so no buffer is rebuilt.
        let stalled = matches!(self.state.gui.reach_overlay.status, ReachStatus::Computing)
            && self
                .state
                .gui
                .reach_overlay
                .requested_at
                .is_some_and(|at| at.elapsed() >= REACH_STALL_GRACE);
        if stalled {
            let lane = self.compute.lane_snapshot(ComputeLane::Reach);
            if matches!(lane.state, LaneState::Idle) && lane.queue_depth == 0 {
                self.state.gui.reach_overlay.clear();
            }
        }

        // The key already holds the answer, or the request for it. A resubmit
        // would cancel the walk that is about to answer, because the lane's
        // rule is latest-wins.
        let spec = self
            .state
            .session()
            .find_toolpath_config_by_id(id)
            .and_then(|(index, _)| self.state.session().reach_map_spec(index, None));
        let key = spec
            .as_ref()
            .map(rs_cam_core::maps::reach_map_cache::ReachRequestKey::of);
        let overlay = &self.state.gui.reach_overlay;
        if overlay.toolpath == Some(id) && overlay.key == key {
            return;
        }

        let overlay = &mut self.state.gui.reach_overlay;
        overlay.toolpath = Some(id);
        overlay.key = key;
        overlay.surface = None;
        match spec {
            Some(spec) => {
                overlay.status = ReachStatus::Computing;
                overlay.requested_at = Some(Instant::now());
                self.compute.submit_reach_map(crate::compute::ReachRequest {
                    toolpath_id: id,
                    spec,
                });
            }
            None => {
                overlay.status = ReachStatus::Idle;
                overlay.requested_at = None;
            }
        }
        self.pending_upload = true;
    }
}
