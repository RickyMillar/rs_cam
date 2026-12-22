#![deny(clippy::indexing_slicing)]

mod export;
#[cfg(feature = "web")]
pub(crate) use export::render_filename;
pub mod file_dialog;
pub(crate) mod gpu_upload;
mod input;
#[cfg(feature = "mcp")]
pub(crate) mod mcp;
mod obstacle_marks;
mod pin_marks;
/// The `basis` object of the MCP `get_suggest_rationale` tool, as a pure
/// function of the Suggest profile (G10: a test reads it).
#[cfg(feature = "mcp")]
pub use mcp::suggest_basis_json;
mod simulation;
pub mod synthetic_input;
mod viewport;

use crate::controller::AppController;
use crate::render::RenderResources;
use crate::state::Workspace;

/// What the unsaved-changes dialog is guarding — the action that runs once
/// the operator answers Save or Discard.
///
/// G-OPENGUARD (F1.12): the dialog used to guard exactly one action, so it
/// was a `bool` and every button ended in `ViewportCommand::Close`. File ›
/// Open / Ctrl+O discards the project just as thoroughly as quitting does
/// and asked nothing. One dialog, one set of three answers, one variant for
/// each thing it can guard — rather than a second dialog that would drift
/// from this one. Stage 3 P3 adds New project and Open recent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsavedGuard {
    /// Close the window.
    Quit,
    /// Open another project, replacing this one.
    OpenJob,
    /// Start an empty project, replacing this one.
    NewProject,
    /// Open this project file from File ▸ Open recent, replacing this one.
    OpenRecent(std::path::PathBuf),
}

/// The first step of a File event that replaces or writes the project
/// (GUI fix plan Stage 3, P3). [`project_file_step`] decides it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectFileStep {
    /// The project has unsaved changes: show the one unsaved-changes
    /// dialog for this guard. Nothing changes until the operator answers.
    Ask(UnsavedGuard),
    /// Nothing is lost: run the guarded action now, through the routine
    /// that the dialog also runs (`proceed_past_unsaved_guard`).
    Proceed(UnsavedGuard),
    /// Open this file dialog off the frame (F218), and run `then` on the
    /// pick.
    Dialog {
        request: file_dialog::FileDialogRequest,
        then: file_dialog::AfterPick,
    },
}

/// The first step of `event`, or `None` for an event that is not
/// New project, Open recent or Save project as.
///
/// - New project and Open recent replace the project. A project with
///   unsaved changes asks first, as File ▸ Open does (`gui.dirty`).
/// - Save project as always asks for a path, also when the project has
///   one, and then saves through the save path (`AfterPick::SaveJob`).
#[must_use]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: AppEvent::NewProject, AppEvent::OpenRecentProject, AppEvent::SaveProjectAs)"
)]
pub fn project_file_step(
    state: &crate::state::AppState,
    event: &crate::ui::AppEvent,
) -> Option<ProjectFileStep> {
    use crate::ui::AppEvent;
    let replace = |guard: UnsavedGuard| {
        if state.gui.dirty {
            ProjectFileStep::Ask(guard)
        } else {
            ProjectFileStep::Proceed(guard)
        }
    };
    match event {
        AppEvent::NewProject => Some(replace(UnsavedGuard::NewProject)),
        AppEvent::OpenRecentProject(path) => Some(replace(UnsavedGuard::OpenRecent(path.clone()))),
        AppEvent::SaveProjectAs => Some(ProjectFileStep::Dialog {
            request: project_save_request(state.gui.file_path.as_deref()),
            then: file_dialog::AfterPick::SaveJob,
        }),
        _ => None,
    }
}

/// The save dialog of a project file. It starts in the folder of
/// `current` and suggests its file name; with no `current` it suggests
/// `project.toml`. File ▸ Save project, Save project as and the
/// unsaved-changes dialog use it.
#[must_use]
pub fn project_save_request(current: Option<&std::path::Path>) -> file_dialog::FileDialogRequest {
    let name = current.and_then(std::path::Path::file_name).map_or_else(
        || "project.toml".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    file_dialog::FileDialogRequest::save_file()
        .filter("TOML project", &["toml"])
        .file_name(&name)
        .directory(current.and_then(std::path::Path::parent))
}

use crate::ui::components::{Notice, NoticeStack, Role};

impl UnsavedGuard {
    /// The verb the dialog's buttons end in.
    fn verb(&self) -> &'static str {
        match self {
            Self::Quit => "Quit",
            Self::OpenJob => "Open\u{2026}",
            Self::NewProject => "New project",
            Self::OpenRecent(_) => "Open project",
        }
    }

    /// What the operator is about to lose the project to.
    fn consequence(&self) -> &'static str {
        match self {
            Self::Quit => "Quitting will close this project.",
            Self::OpenJob | Self::OpenRecent(_) => "Opening another project will replace this one.",
            Self::NewProject => "A new project will replace this one.",
        }
    }
}

pub struct RsCamApp {
    pub(crate) controller: AppController,
    /// The egui context, held so [`RsCamApp::off_frame_pump`] can dispatch
    /// without an `eframe::Frame` or an `egui::Ui` — neither of which exists
    /// outside a paint. Cheap `Arc` handle; `Clone + Send + Sync`.
    ///
    /// `pump_dispatch` reads the field inside its `#[cfg(feature = "mcp")]`
    /// arm alone, so a build without the `mcp` feature never reads it.
    #[cfg(feature = "mcp")]
    egui_ctx: egui::Context,
    /// Cached viewport rect for click detection.
    viewport_rect: egui::Rect,
    /// Flag: need to load checkpoint mesh for backward scrubbing on next frame.
    pending_checkpoint_load: bool,
    /// A C4 (design A Q4): the F12 screenshot request that came during a
    /// camera move. The frame sends it on the first frame after the move
    /// ends, so the file holds the end pose. One shot.
    screenshot_after_motion: Option<egui::UserData>,
    /// Frame counter for auto-screenshot mode (RS_CAM_SCREENSHOT env var).
    auto_screenshot_frame: Option<u32>,
    /// G-LV.1 repro lever (RS_CAM_MINIMIZE_AFTER_FRAMES env var): frames left
    /// before this window minimises itself. `None` = never, which is every
    /// normal session.
    minimize_after_frames: Option<u32>,
    /// The unsaved-changes confirmation dialog, and what it is guarding.
    /// `None` means it is not shown. See [`UnsavedGuard`].
    unsaved_guard: Option<UnsavedGuard>,
    /// F218: the one open file dialog. It runs on its own thread, so the
    /// frame and the MCP drain do not stop while it is open.
    file_dialogs: file_dialog::FileDialogSlot,
    /// The settings file that File ▸ Open recent writes to, or `None` when
    /// no path resolved (`settings::settings_path`).
    settings_path: Option<std::path::PathBuf>,
    /// The project path at the last check of
    /// [`RsCamApp::remember_recent_project`].
    recent_seen: Option<std::path::PathBuf>,
    /// Every upload-time overlay dial, as one comparable key. See the
    /// detector in [`RsCamApp::update`].
    last_overlay_upload_key: OverlayUploadKey,
    /// Track the active drill op's target selection (toolpath id + picked
    /// holes) so the viewport markers re-upload when it changes from any
    /// source (viewport pick, panel buttons, selection change).
    /// P4.4: the upload trigger of the selection highlight and the drill
    /// markers (the report `Arc` of the drawn toolpath).
    selection_report_detector: crate::state::selection_highlight::ReportDetector,
    /// P4.5: the item under the pointer in pick mode, and its upload
    /// trigger. The viewport sets `hover_upload_pending` on a change only;
    /// the frame loop then uploads the hover buffer alone.
    hover_detector: crate::state::selection_highlight::HoverDetector,
    hover_upload_pending: bool,
    /// Geometry selection P4.6: the upload trigger of the tab marks of the
    /// tab editor. The viewport sets `tab_upload_pending` on a change of
    /// the layout or of the drag only.
    tab_marks_detector: crate::state::tab_edit::TabMarksDetector,
    tab_upload_pending: bool,
    /// MCP request receiver (populated when `--mcp` is passed).
    #[cfg(feature = "mcp")]
    mcp_receiver: Option<std::sync::mpsc::Receiver<crate::mcp_bridge::McpRequest>>,
    /// A/M12 — read payloads this thread republishes each frame so the MCP
    /// server can answer status calls while the frame loop is stalled behind
    /// a generation. Shared with the server thread.
    #[cfg(feature = "mcp")]
    mcp_reads: crate::mcp_bridge::McpReadCache,
    /// When [`Self::mcp_reads`] is made again. The publish is rate limited,
    /// so it stays off the per-frame hot path.
    #[cfg(feature = "mcp")]
    mcp_reads_next_publish: Option<std::time::Instant>,
    /// The undo steps of the web host: one for each command that changed
    /// the project, from each author. `None` in the desktop application.
    #[cfg(feature = "web")]
    pub(crate) host_undo: Option<crate::web::undo::HostUndo>,
    /// The cycle times that the web host shows.
    #[cfg(feature = "web")]
    pub(crate) host_times: crate::web::times::CycleTimes,
    /// How fine the live mesh of the web host is. `None` in the desktop
    /// application.
    #[cfg(feature = "web")]
    pub(crate) host_live_mesh: Option<crate::web::bulk::Fineness>,
    /// The load charts of the web host.
    #[cfg(feature = "web")]
    pub(crate) host_loads: crate::web::load::LoadCharts,
    /// The program that the page of the web host shows.
    #[cfg(feature = "web")]
    pub(crate) host_export: Option<crate::web::export::PreparedExport>,
}

/// What an MCP server needs to reach this application: the request channel
/// and the reads that need no frame. The stdio server and the web host
/// build their servers from it.
#[cfg(feature = "mcp")]
#[derive(Clone)]
pub(crate) struct McpDoor {
    tx: std::sync::mpsc::Sender<crate::mcp_bridge::McpRequest>,
    egui_ctx: egui::Context,
    generation: crate::compute::GenerationControl,
    memory: crate::compute::MemoryControl,
    reads: crate::mcp_bridge::McpReadCache,
}

#[cfg(feature = "mcp")]
impl McpDoor {
    /// A server on this door. The caller attaches its own waker.
    pub(crate) fn server(&self) -> crate::mcp_server::EmbeddedCamServer {
        crate::mcp_server::EmbeddedCamServer::new(
            self.tx.clone(),
            self.egui_ctx.clone(),
            self.generation.clone(),
            self.reads.clone(),
        )
        .with_memory(self.memory.clone())
    }
}

/// Open the MCP request channel of `controller`.
#[cfg(feature = "mcp")]
fn open_mcp_door(
    controller: &mut AppController,
    egui_ctx: &egui::Context,
    reads: &crate::mcp_bridge::McpReadCache,
) -> (
    McpDoor,
    std::sync::mpsc::Receiver<crate::mcp_bridge::McpRequest>,
) {
    controller.pending_mcp = Some(crate::mcp_bridge::PendingMcpCompute::new());
    // W1/W5: the cell the MCP server thread reads plan progress from.
    // `generation_status` is answered off the frame loop, so a controller
    // field is unreachable there.
    controller.set_plan_beat(reads.plan_handle());
    let (tx, rx) = std::sync::mpsc::channel();
    let door = McpDoor {
        tx,
        egui_ctx: egui_ctx.clone(),
        // A/M12: the server's second door onto the compute lane. Taken
        // here, on the application thread, because the backend lives on the
        // controller. It is usable from any thread after that.
        generation: controller.generation_control(),
        memory: controller.memory_control(),
        reads: reads.clone(),
    };
    (door, rx)
}

/// Ceiling for a workspace's left / right panel, in points (P6, 2026-09-08).
///
/// egui remembers a resizable panel's width across frames and across window
/// resizes, and does not shrink it when the window shrinks. A pair dragged
/// wide on a big monitor therefore survives into a 1400 x 900 capture and can
/// leave the 3D view nothing — `screenshot_gui` came back with no viewport at
/// all. This is the ceiling on each side; `panel::MIN_VIEWPORT_WIDTH` is the
/// floor under the view itself, and the two are deliberately separate: this
/// one bounds a user drag, that one bounds the arithmetic.
pub const SIDE_PANEL_MAX_WIDTH: f32 = 420.0;

/// The default width of the inspector, the right panel of the Setup and the
/// Toolpaths workspaces, in points.
///
/// R4 (operator ruling 2026-10-30) set 340 for the Toolpaths inspector. GUI
/// fix plan Stage 4 P5 (ruling L1, 2026-12-16) gives the Setup inspector the
/// same width and the same panel id, `"inspector"`. egui stores a panel
/// width per id, so a drag in one workspace holds in the other.
pub const INSPECTOR_DEFAULT_WIDTH: f32 = 340.0;

/// The default width of the left rail of each workspace, in points. It names
/// the width that the three rails had before Stage 4; Stage 4 changes no left
/// width (ruling L6).
pub const RAIL_DEFAULT_WIDTH: f32 = 240.0;

/// The default width of the Simulation inspector, in points.
///
/// Measured, not guessed (inspector clean-up round 3). The sentry
/// `the_sim_inspector_is_tabbed_ic3` draws the Metrics tab of a simulated
/// pocket through `side_panel` and finds the narrowest width at which no
/// text run is elided and none paints past the content edge. It asserts
/// that this constant is at least that width and at most one 8-point step
/// wider. Run it with `-- --nocapture` to print the measurement.
///
/// The measurement of 2026-10-13: at the old 240 points the rail cut the
/// card peaks ("peak 41 % of limit"), the cell-size rows and the row names
/// short. From 304 points nothing is cut. The widest rows are the card
/// header (title, status, peak, two buttons) and the "Radial engagement"
/// row name in the 42 % name column of `DataTable`.
pub const SIM_DIAGNOSTICS_DEFAULT_WIDTH: f32 = 304.0;

/// The space between a side panel's content and the right edge of its
/// scroll area, in points. The floating scroll bar sits in it.
pub const SIDE_PANEL_GUTTER: f32 = crate::ui::tokens::SPACE_3;

/// The edge that a workspace side panel docks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidePanelEdge {
    Left,
    Right,
}

/// The one wrapper for every workspace side panel (G-PANELFIT, 2026-09-23).
///
/// The panel width does not follow the content width. The old wrapper put a
/// bare `ScrollArea::vertical()` in the panel. Its x axis took the content
/// width, and the panel stored that width for the next frame. One wide row
/// thus grew the panel to `SIDE_PANEL_MAX_WIDTH`, and the panel clipped the
/// rest. Here `ScrollArea::both()` sizes the x axis from the panel, and the
/// content `Ui` gets the inner width as its minimum and maximum. Text that
/// wraps keeps its wrap. A row that is still too wide shows a horizontal
/// scroll bar, and the panel keeps its width.
///
/// The content stops [`SIDE_PANEL_GUTTER`] short of the right edge of the
/// scroll area (follow-up 2026-09-24). The egui 0.36 vertical scroll bar
/// floats over the content, so content at the full width touches the panel
/// edge and sits under the scroll bar.
///
/// Do not replace this with `Style::wrap_mode = Wrap` (reverted in
/// b21e3294): that setting breaks grid labels mid-word.
pub fn side_panel(
    ui: &mut egui::Ui,
    edge: SidePanelEdge,
    id: &'static str,
    default_width: f32,
    add: impl FnOnce(&mut egui::Ui),
) {
    let panel = match edge {
        SidePanelEdge::Left => egui::Panel::left(id),
        SidePanelEdge::Right => egui::Panel::right(id),
    };
    panel
        .default_size(default_width)
        .max_size(SIDE_PANEL_MAX_WIDTH)
        .resizable(true)
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let width = (ui.available_width() - SIDE_PANEL_GUTTER).max(0.0);
                    ui.set_min_width(width);
                    ui.set_max_width(width);
                    add(ui);
                });
        });
}

impl RsCamApp {
    /// `mcp_exit` shares the MCP server thread's lifetime with the event-loop
    /// host. It also carries the wakeup that survives a parked frame loop.
    /// `None` is the normal interactive GUI path.
    pub(crate) fn new(
        cc: &eframe::CreationContext<'_>,
        mcp_mode: bool,
        settings: crate::io::app_settings::LoadedSettings,
        #[cfg(feature = "mcp")] mcp_exit: Option<&crate::mcp_lifecycle::McpExitSignal>,
    ) -> Self {
        configure_theme(&cc.egui_ctx);

        if let Some(render_state) = cc.wgpu_render_state.as_ref() {
            let sample_count = crate::render::scene_sample_count(
                &render_state.adapter,
                render_state.target_format,
            );
            let resources = RenderResources::new(
                &render_state.device,
                render_state.target_format,
                sample_count,
            );
            render_state
                .renderer
                .write()
                .callback_resources
                .insert(resources);
        }

        Self::build(
            &cc.egui_ctx,
            mcp_mode,
            settings,
            #[cfg(feature = "mcp")]
            mcp_exit,
        )
    }

    /// Build the application on an egui context, with no window and no GPU.
    ///
    /// [`Self::new`] calls it after it sets the theme and the GPU resources.
    /// The web host calls it with a bare context (`web::host`).
    pub(crate) fn build(
        egui_ctx: &egui::Context,
        mcp_mode: bool,
        settings: crate::io::app_settings::LoadedSettings,
        #[cfg(feature = "mcp")] mcp_exit: Option<&crate::mcp_lifecycle::McpExitSignal>,
    ) -> Self {
        // Auto-screenshot mode: set RS_CAM_SCREENSHOT=1 (or workspace name) to capture and exit.
        let auto_screenshot_frame = std::env::var("RS_CAM_SCREENSHOT").ok().map(|_| 0u32);

        // G-LV.1 repro lever. See `minimize_after_frames`.
        let minimize_after_frames = std::env::var("RS_CAM_MINIMIZE_AFTER_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u32>().ok());

        // B5: the settings file gives the memory budget of the heavy lanes
        // (`crate::io::app_settings`). A missing file, or no `limit` key,
        // gives the default: half of the system RAM
        // (`rs_cam_core::budget::DEFAULT_SYSTEM_FRACTION`, operator ruling
        // 2026-10-02). A file that did not parse gives the default and a
        // Warning toast. File ▸ Preferences changes the budget at run time
        // (`ComputeBackend::set_memory_budget`).
        //
        // `bin/main.rs` read the file ONCE, before the log subscriber. The
        // other sections apply here (`AppController::apply_startup_settings`):
        // the undo depth, the toast durations, the display and simulation
        // defaults, the library folders and the diagnostics switches.
        let settings_path = settings.path.clone();
        let memory_budget = settings.settings.memory_budget();
        tracing::info!(
            limit = ?memory_budget.limit_bytes,
            path = ?settings.path,
            "memory budget from the settings file"
        );
        let mut controller = AppController::with_backend(
            crate::compute::ThreadedComputeBackend::with_configured_budget(
                memory_budget,
                settings.settings.memory_limit,
            ),
        );
        controller.apply_startup_settings(settings.settings);
        if let Some(warning) = settings.warning {
            tracing::warn!("{warning}");
            controller.push_notification(warning, crate::controller::Severity::Warning);
        }

        // Set up MCP channel and spawn server thread if requested.
        #[cfg(feature = "mcp")]
        let mcp_reads = crate::mcp_bridge::McpReadCache::new();
        #[cfg(feature = "mcp")]
        let mcp_receiver = if mcp_mode {
            let (door, rx) = open_mcp_door(&mut controller, egui_ctx, &mcp_reads);

            if let Some(exit_signal) = mcp_exit {
                let thread_exit = exit_signal.clone();
                let spawn_result =
                    std::thread::Builder::new()
                        .name("mcp-server".into())
                        .spawn(move || {
                            // Created before any fallible setup. A return or an
                            // unwind crossing this outer server-thread closure
                            // reports failure unless `waiting()` completed
                            // successfully. Detached handler-task panics do not
                            // unwind this closure and are not covered here.
                            let mut completion =
                                crate::mcp_lifecycle::McpCompletionGuard::new(thread_exit.clone());
                            let rt = match tokio::runtime::Runtime::new() {
                                Ok(rt) => rt,
                                Err(e) => {
                                    tracing::error!("Failed to create tokio runtime for MCP: {e}");
                                    return;
                                }
                            };
                            let clean_eof = rt.block_on(async move {
                                let waker = thread_exit.waker();
                                let server = door.server().with_waker(waker);
                                let tool_router =
                                    crate::mcp_server::EmbeddedCamServer::into_tool_router();

                                use rmcp::ServiceExt as _;

                                let mut router = rmcp::handler::server::router::Router::new(server);
                                router.tool_router = tool_router;

                                tracing::info!("Starting embedded MCP server on stdio");
                                match router.serve(rmcp::transport::stdio()).await {
                                    Ok(service) => match service.waiting().await {
                                        Ok(rmcp::service::QuitReason::Closed) => true,
                                        Ok(reason) => {
                                            tracing::error!(
                                                "MCP service stopped without clean EOF: {reason:?}"
                                            );
                                            false
                                        }
                                        Err(e) => {
                                            tracing::error!("MCP service error: {e}");
                                            false
                                        }
                                    },
                                    Err(e) => {
                                        tracing::error!("MCP serve error: {e}");
                                        false
                                    }
                                }
                            });
                            if clean_eof {
                                completion.mark_clean();
                                tracing::info!("Embedded MCP server reached clean EOF");
                            } else {
                                tracing::error!("Embedded MCP server shut down after failure");
                            }
                        });
                if let Err(e) = spawn_result {
                    tracing::error!("Failed to spawn MCP server thread: {e}");
                    exit_signal.request_failure();
                }
            } else {
                tracing::error!("MCP mode started without an event-loop exit signal");
            }

            Some(rx)
        } else {
            None
        };
        #[cfg(not(feature = "mcp"))]
        let _ = mcp_mode;

        // Load job file if RS_CAM_JOB is set
        let mut loaded_a_job = false;
        if let Ok(job_path) = std::env::var("RS_CAM_JOB") {
            let path = std::path::Path::new(&job_path);
            match controller.open_job_from_path(path) {
                Ok(()) => {
                    loaded_a_job = true;
                    tracing::info!("Loaded job from {}", path.display());
                }
                Err(e) => tracing::error!("Failed to load job: {e}"),
            }
        }

        // Select a specific setup by index via RS_CAM_SETUP
        if let Ok(setup_str) = std::env::var("RS_CAM_SETUP")
            && let Ok(idx) = setup_str.parse::<usize>()
            && let Some(setup) = controller.state().session().list_setups().get(idx)
        {
            let setup_id = setup.id;
            controller.set_focus(crate::state::selection::Selection::Setup(setup_id));
        }

        // Switch workspace if requested via env var.
        //
        // Through `switch_workspace`, not by assigning the field: a workspace
        // carries per-workspace overlay defaults (P6), and a bare assignment
        // would land the auto-screenshot in Simulation with the Toolpaths
        // overlay set — no simulated stock, no collisions.
        if let Ok(val) = std::env::var("RS_CAM_SCREENSHOT") {
            let target = match val.to_lowercase().as_str() {
                "setup" => Some(Workspace::Setup),
                "toolpaths" => Some(Workspace::Toolpaths),
                "simulation" | "sim" => Some(Workspace::Simulation),
                _ => None,
            };
            if let Some(target) = target {
                crate::ui::overlays::registry::switch_workspace(controller.state_mut(), target);
            }
        }

        let last_overlay_upload_key = overlay_upload_key(controller.state());

        let mut app = Self {
            controller,
            #[cfg(feature = "mcp")]
            egui_ctx: egui_ctx.clone(),
            viewport_rect: egui::Rect::NOTHING,
            pending_checkpoint_load: false,
            screenshot_after_motion: None,
            auto_screenshot_frame,
            minimize_after_frames,
            unsaved_guard: None,
            file_dialogs: file_dialog::FileDialogSlot::new(egui_ctx.clone()),
            settings_path,
            recent_seen: None,
            last_overlay_upload_key,
            selection_report_detector: Default::default(),
            hover_detector: Default::default(),
            hover_upload_pending: false,
            tab_marks_detector: Default::default(),
            tab_upload_pending: false,
            #[cfg(feature = "mcp")]
            mcp_receiver,
            #[cfg(feature = "mcp")]
            mcp_reads,
            #[cfg(feature = "mcp")]
            mcp_reads_next_publish: None,
            #[cfg(feature = "web")]
            host_undo: None,
            #[cfg(feature = "web")]
            host_times: Default::default(),
            #[cfg(feature = "web")]
            host_loads: Default::default(),
            #[cfg(feature = "web")]
            host_live_mesh: None,
            #[cfg(feature = "web")]
            host_export: None,
        };

        // G-WSMENU (2026-09-10): the third `open_job_from_path` route. The
        // fit runs here, once, after the load above — the alternative is an
        // auto-screenshot run framed on an empty default scene. Same routine
        // as the other two routes and as Reset View.
        if loaded_a_job {
            crate::state::camera::frame_new_work(
                app.controller.state_mut(),
                crate::state::camera::CameraWrite::Instant,
            );
        }
        app
    }

    /// The application with no window, for the web host. The MCP door is
    /// open and no stdio server runs: the caller owns the transport.
    #[cfg(feature = "web")]
    pub(crate) fn headless(
        egui_ctx: &egui::Context,
        settings: crate::io::app_settings::LoadedSettings,
    ) -> (Self, McpDoor) {
        let undo_depth = settings.settings.general.undo_depth;
        let mut app = Self::build(egui_ctx, false, settings, None);
        let (door, requests) = open_mcp_door(&mut app.controller, egui_ctx, &app.mcp_reads);
        app.mcp_receiver = Some(requests);
        app.host_undo = Some(crate::web::undo::HostUndo::new(undo_depth));
        (app, door)
    }

    /// "Show me" (geometry selection P4.4): fit the camera to the items
    /// `keys` of the toolpath `id` in the display frame
    /// (`display_frame::selection_frame_bounds`) and flash them in the hover
    /// colour for `tokens::MOTION_SLOW`. `now` is the egui time. Returns
    /// the framed box, or `None` (and changes nothing) when no key gives a
    /// point. The GUI button and MCP `set_ui_view {frame_items}` both call
    /// it.
    pub(crate) fn frame_selection_items(
        &mut self,
        id: crate::state::toolpath::ToolpathId,
        keys: Vec<rs_cam_core::selection::MatchKey>,
        now: f64,
        how: crate::state::camera::CameraWrite,
    ) -> Option<rs_cam_core::geo::BoundingBox3> {
        let bbox = crate::state::display_frame::selection_frame_bounds(
            self.controller.state().session(),
            id,
            &keys,
        )?;
        let (min, max) = crate::state::camera::bbox_corners(&bbox);
        let frame = self.controller.state().camera.free_frame();
        self.controller
            .state_mut()
            .camera
            .frame(min, max, frame, how);
        self.controller.state_mut().viewport.selection_flash =
            Some(crate::state::viewport::SelectionFlash {
                toolpath: id,
                keys,
                until: now + f64::from(crate::ui::tokens::MOTION_SLOW),
            });
        Some(bbox)
    }

    /// "Show me" of an open shape (geometry selection P4.9): fit the camera
    /// to the items `keys` of the model `model_id`, in the model frame (the
    /// frame the model panel shows). Returns the framed box, or `None` (and
    /// changes nothing) when no key names an item of the model.
    pub(crate) fn frame_model_items(
        &mut self,
        model_id: crate::state::job::ModelId,
        keys: &[rs_cam_core::selection::MatchKey],
        how: crate::state::camera::CameraWrite,
    ) -> Option<rs_cam_core::geo::BoundingBox3> {
        let bbox = crate::interaction::picking::model_items_bounds(
            self.controller.state().session(),
            model_id,
            keys,
        )?;
        let (min, max) = crate::state::camera::bbox_corners(&bbox);
        let frame = self.controller.state().camera.free_frame();
        self.controller
            .state_mut()
            .camera
            .frame(min, max, frame, how);
        Some(bbox)
    }

    // --- Layout methods ---

    fn draw_setup_layout(&mut self, ui: &mut egui::Ui) {
        // Left panel: setup list with summary cards
        side_panel(
            ui,
            SidePanelEdge::Left,
            "setup_tree",
            RAIL_DEFAULT_WIDTH,
            |ui| {
                let (state, events) = self.controller.state_ref_and_events_mut();
                crate::ui::setup_panel::draw(ui, state, events);
            },
        );

        // Right panel: the inspector, the same panel as in Toolpaths.
        side_panel(
            ui,
            SidePanelEdge::Right,
            "inspector",
            INSPECTOR_DEFAULT_WIDTH,
            |ui| {
                let (state, events) = self.controller.state_and_events_mut();
                crate::ui::properties::draw(ui, state, events);
            },
        );

        let col_count = self
            .controller
            .state()
            .simulation
            .checks
            .total_collision_count();
        let lane_snapshots = self.controller.lane_snapshots();
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            // DC7: the bar carries the load-warnings count and reports the
            // click. The controller owns the list, so the open decision is
            // taken here.
            let mut bar_events = Vec::new();
            let open_warnings = crate::ui::status_bar::draw(
                ui,
                self.controller.state(),
                col_count,
                &lane_snapshots,
                self.controller.load_warnings(),
                &mut bar_events,
            );
            self.controller.events_mut().extend(bar_events);
            if open_warnings {
                self.controller.set_show_load_warnings(true);
            }
            if let Some(msg) = self.controller.status_message() {
                ui.separator();
                ui.label(egui::RichText::new(msg).color(crate::ui::tokens::CAUTION));
            }
        });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(crate::ui::tokens::SURFACE_SUNKEN)
                    .inner_margin(0.0),
            )
            .show(ui, |ui| {
                self.draw_viewport(ui);
            });
    }

    fn draw_readiness_layout(&mut self, ui: &mut egui::Ui) {
        // Job-readiness dashboard (W3.8): a focused, centred "is this safe to
        // cut?" page — no side panels or viewport, just the consolidated
        // verdict. Status bar stays for consistency with the other workspaces.
        let col_count = self
            .controller
            .state()
            .simulation
            .checks
            .total_collision_count();
        let lane_snapshots = self.controller.lane_snapshots();
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            // DC7: the bar carries the load-warnings count and reports the
            // click. The controller owns the list, so the open decision is
            // taken here.
            let mut bar_events = Vec::new();
            let open_warnings = crate::ui::status_bar::draw(
                ui,
                self.controller.state(),
                col_count,
                &lane_snapshots,
                self.controller.load_warnings(),
                &mut bar_events,
            );
            self.controller.events_mut().extend(bar_events);
            if open_warnings {
                self.controller.set_show_load_warnings(true);
            }
            if let Some(msg) = self.controller.status_message() {
                ui.separator();
                ui.label(egui::RichText::new(msg).color(crate::ui::tokens::CAUTION));
            }
        });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(crate::ui::tokens::SURFACE_SUNKEN)
                    .inner_margin(16.0),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_max_width(560.0);
                    let (state, events) = self.controller.state_ref_and_events_mut();
                    crate::ui::readiness_panel::draw(ui, state, events);
                });
            });
    }

    fn draw_toolpath_layout(&mut self, ui: &mut egui::Ui) {
        // W3 - the operation panel needs three facts `AppState` does not
        // hold: where the generation plan has got to, whether the analysis
        // lane is simulating, and the question a plan waits on. They are
        // read HERE, before the panel borrows the controller, and they are
        // NOT mirrored onto `AppState`: a mirrored copy is a second store.
        let lane_snapshots = self.controller.lane_snapshots();
        let panel_ctx = crate::ui::toolpath_panel::PanelContext {
            // The analysis lane also runs collision checks, and a collision
            // check carves no stock. The lane's own job label is what the
            // status bar tells them apart by.
            analysis_simulating: lane_snapshots
                .iter()
                .find(|lane| lane.lane == crate::compute::ComputeLane::Analysis)
                .is_some_and(|lane| {
                    lane.is_active()
                        && lane
                            .current_job
                            .as_deref()
                            .is_some_and(|job| job.starts_with("Simulation"))
                }),
            plan: self.controller.generation_plan_progress(),
            pending_confirm: self
                .controller
                .pending_plan_confirm()
                .map(|confirm| confirm.message.clone()),
        };

        // Left panel: operation queue
        side_panel(
            ui,
            SidePanelEdge::Left,
            "toolpath_tree",
            RAIL_DEFAULT_WIDTH,
            |ui| {
                let (state, events) = self.controller.state_and_events_mut();
                crate::ui::toolpath_panel::draw(ui, state, &panel_ctx, events);
            },
        );

        // Right panel: the inspector, the same panel as in Setup
        // (`INSPECTOR_DEFAULT_WIDTH`; the maximum is `SIDE_PANEL_MAX_WIDTH`).
        side_panel(
            ui,
            SidePanelEdge::Right,
            "inspector",
            INSPECTOR_DEFAULT_WIDTH,
            |ui| {
                let (state, events) = self.controller.state_and_events_mut();
                crate::ui::properties::draw(ui, state, events);
            },
        );

        let col_count = self
            .controller
            .state()
            .simulation
            .checks
            .total_collision_count();
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            // DC7: the bar carries the load-warnings count and reports the
            // click. The controller owns the list, so the open decision is
            // taken here.
            let mut bar_events = Vec::new();
            let open_warnings = crate::ui::status_bar::draw(
                ui,
                self.controller.state(),
                col_count,
                &lane_snapshots,
                self.controller.load_warnings(),
                &mut bar_events,
            );
            self.controller.events_mut().extend(bar_events);
            if open_warnings {
                self.controller.set_show_load_warnings(true);
            }
            if let Some(msg) = self.controller.status_message() {
                ui.separator();
                ui.label(egui::RichText::new(msg).color(crate::ui::tokens::CAUTION));
            }
        });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(crate::ui::tokens::SURFACE_SUNKEN)
                    .inner_margin(0.0),
            )
            .show(ui, |ui| {
                self.draw_viewport(ui);
            });
    }

    fn draw_simulation_layout(&mut self, ui: &mut egui::Ui) {
        // (The old `sim_analysis_bar` top strip — Debug / Cut Metrics /
        // Highlight / Record trace — was consolidated into the right-panel
        // Inspector's "View" section. One place for all display settings.)

        // Bottom panel: transport, verdict pills and the boundary timeline.
        // The panel is not resizable and follows its content. The cut-metric
        // lines over time are on the Inspector's cards (operator request
        // 2026-10-02); the bottom time-series drawer is deleted.
        let bottom_panel = egui::Panel::bottom("sim_transport")
            .min_size(60.0)
            .max_size(240.0)
            .resizable(false)
            .default_size(120.0);
        bottom_panel.show(ui, |ui| {
            let (state, events) = self.controller.state_and_events_mut();
            let parts = state.split_mut();
            crate::ui::sim_timeline::draw(ui, parts.simulation, parts.session, parts.gui, events);
        });

        // Left panel: operation list
        side_panel(
            ui,
            SidePanelEdge::Left,
            "sim_op_list",
            RAIL_DEFAULT_WIDTH,
            |ui| {
                let (state, events) = self.controller.state_and_events_mut();
                let parts = state.split_mut();
                crate::ui::sim_op_list::draw(
                    ui,
                    parts.simulation,
                    parts.session,
                    parts.gui,
                    parts.viewport,
                    events,
                );
            },
        );

        // Right panel: diagnostics
        side_panel(
            ui,
            SidePanelEdge::Right,
            "sim_diagnostics",
            SIM_DIAGNOSTICS_DEFAULT_WIDTH,
            |ui| {
                let (state, events) = self.controller.state_and_events_mut();
                let trace_before = state.simulation.open_trace;
                let parts = state.split_mut();
                crate::ui::sim_diagnostics::draw(
                    ui,
                    parts.simulation,
                    parts.session,
                    parts.gui,
                    events,
                );
                // A card's `< >` button set the trace on this frame. Open it
                // through the one door, which closes the other modals first.
                if let Some(metric) = state.simulation.open_trace
                    && trace_before != Some(metric)
                {
                    state.open_cut_metric_trace(metric);
                }
            },
        );

        // Central panel: 3D viewport
        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(crate::ui::tokens::SURFACE_SUNKEN)
                    .inner_margin(0.0),
            )
            .show(ui, |ui| {
                self.draw_viewport(ui);
            });

        let playback = &self.controller.state().simulation.playback;
        if playback.playing || playback.display_mesh_preview {
            egui::Area::new(egui::Id::new("sim_preview_quality_notice"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 54.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgba_unmultiplied(
                            crate::ui::tokens::TINT_CAUTION.r(),
                            crate::ui::tokens::TINT_CAUTION.g(),
                            crate::ui::tokens::TINT_CAUTION.b(),
                            220,
                        ))
                        .corner_radius(5)
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(
                                    "Mesh quality reduced for playback — pause for full render",
                                )
                                .small()
                                .strong()
                                .color(crate::ui::tokens::CAUTION),
                            );
                        });
                });
        }
    }

    /// Save an egui screenshot to a PNG file in `dir`, the
    /// `[paths] screenshots` folder, or in the current folder when `dir` is
    /// `None`.
    fn save_screenshot(image: &egui::ColorImage, dir: Option<&std::path::Path>) {
        let pixels: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
            .collect();
        let img_buf: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            match image::ImageBuffer::from_raw(image.size[0] as u32, image.size[1] as u32, pixels) {
                Some(buf) => buf,
                None => {
                    tracing::error!("Failed to create image buffer from screenshot");
                    return;
                }
            };

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        // `[paths] screenshots`; with no value, the current folder, as
        // before the setting existed.
        let name = format!("screenshot_{timestamp}.png");
        let path = match dir {
            Some(dir) => {
                if let Err(e) = std::fs::create_dir_all(dir) {
                    tracing::error!("Failed to make screenshot folder {}: {e}", dir.display());
                }
                dir.join(name)
            }
            None => std::path::PathBuf::from(name),
        };
        match img_buf.save(&path) {
            Ok(()) => tracing::info!("Screenshot saved to {}", path.display()),
            Err(e) => tracing::error!("Failed to save screenshot: {e}"),
        }
    }
}

impl RsCamApp {
    /// The frame-independent half of a frame: everything in [`Self::draw_frame`]
    /// that needs neither an `eframe::Frame` nor an `egui::Ui`.
    ///
    /// A field census of the whole 6,146-line `app/mcp.rs` is the reason this
    /// is a short function rather than a rewrite: MCP handlers touch
    /// `self.controller` (169 sites), `mcp_reads`, `mcp_receiver` and
    /// `mcp_reads_next_publish`, and **nothing else** — not
    /// `viewport_rect`, not `pending_checkpoint_load` (the camera is on
    /// `AppState` since design A C2). `egui::Context` reaches
    /// exactly one handler (`ScreenshotGui`) and is `Clone + Send + Sync`. So
    /// no handler had to move and no `McpRequestKind` arm had to change.
    ///
    /// Called from **two** places, in the same order both times: here, from
    /// the host's `about_to_wait`, and from `draw_frame` at the position the
    /// three calls it replaced already occupied. It is idempotent and near
    /// free on an empty channel, so the non-MCP path does not regress.
    fn pump_dispatch(&mut self) {
        self.controller.drain_compute_results();

        // `egui::Context` is a cheap `Arc` handle; the clone is to release the
        // borrow of `self` before the `&mut self` call, not a copy of anything.
        #[cfg(feature = "mcp")]
        {
            let ctx = self.egui_ctx.clone();
            self.drain_mcp_requests(&ctx);
            // Arms an in-flight `screenshot_gui`; issuing the capture still
            // needs a real frame, which is the one honest boundary (§6 of
            // `DISPATCH_DECOUPLING_DESIGN.md`).
            self.pump_mcp_gui_screenshot(&ctx);
            // Refuses an in-flight `ui_input` on a window that does not
            // paint; only a painted pass takes its steps.
            self.pump_mcp_ui_input();
        }
    }

    /// Dispatch MCP work and advance deferred compute **without a paint**.
    ///
    /// This is the answer to G-LV.1. On Wayland a hidden, occluded or
    /// screen-locked surface never gets a compositor frame callback, so winit
    /// never emits `RedrawRequested` and no frame ever runs — but
    /// `Event::AboutToWait` is dispatched unconditionally on every event-loop
    /// iteration (`winit-0.30.13 .../wayland/event_loop/mod.rs:515`, with no
    /// reference to frame-callback state). Everything below was frame-coupled
    /// by where the drain was written, not by the platform.
    ///
    /// Does NOT open the frame bracket and does NOT count as a frame — see
    /// [`crate::mcp_bridge::FrameLoopBeat::pump_beat`].
    pub(crate) fn off_frame_pump(&mut self) {
        self.pump_dispatch();
        self.controller.process_auto_regen();
        // P5 — keep the reach-map overlay pointed at the current selection.
        // Beside `process_auto_regen` on both pump paths, because a selection
        // made while the surface is parked must still resolve a request.
        self.controller.process_reach_overlay();
        // P4.7: the flat faces of an STL that the selected toolpath needs.
        self.controller.process_model_faces();
        // SEL-2: the ray-pick BVH of each mesh model, after the faces.
        self.controller.process_model_pick_index();
        #[cfg(feature = "mcp")]
        self.mcp_pump_beat();
    }

    /// Whether the event loop must keep waking on a timer rather than
    /// sleeping until the next external event.
    ///
    /// **This is the safety net, not the mechanism.** MCP *enqueues* wake the
    /// loop through the `GuiWaker`, so no read waits on this. What needs it is
    /// work that completes with nobody to announce it: a compute result
    /// arrives on an `mpsc` channel from a worker thread that requests no
    /// repaint and holds no proxy, and the only thing that ever noticed was
    /// the next frame's poll (`app.rs`'s `active_lanes` re-request) — which is
    /// precisely the polling loop a park stops. `generate_all`'s fixpoint
    /// round handoff lives on that path, and it is what the 2026-08-07
    /// incident actually died on.
    ///
    /// Armed only while something is genuinely outstanding, so an idle session
    /// still sleeps.
    pub(crate) fn needs_pump_tick(&self) -> bool {
        if self.controller.awaiting_deferred_completions() > 0 {
            return true;
        }
        // An open scrub stock request: its answer can sit in the channel
        // after the analysis lane went idle.
        if matches!(
            self.controller.state().simulation.playback.scrub_stock,
            crate::state::simulation::ScrubStock::Waiting(_)
        ) {
            return true;
        }
        self.controller
            .lane_snapshots()
            .into_iter()
            .any(|lane| lane.is_active() || lane.queue_depth > 0)
    }
}

impl RsCamApp {
    /// File ▸ Open recent: put the project path at the front of the recent
    /// list, and write the list to the settings file.
    ///
    /// `gui.file_path` changes only on a successful open
    /// (`open_job_from_path`) or a successful save to a new path
    /// (`save_job_to_path`), from any door: the menu, a key, the
    /// unsaved-changes dialog or MCP. A save to the same path changes
    /// nothing, and that path is at the front already. A new project sets
    /// no path and pushes nothing.
    pub(crate) fn remember_recent_project(&mut self) {
        let current = self.controller.state().gui.file_path.clone();
        if current == self.recent_seen {
            return;
        }
        self.recent_seen.clone_from(&current);
        let Some(path) = current else {
            return;
        };
        let path = std::path::absolute(&path).unwrap_or(path);
        let paths = &mut self.controller.state_mut().app_settings.paths;
        paths.push_recent_project(path, crate::ui::actions::RECENT_PROJECTS_MAX);
        let Some(file) = &self.settings_path else {
            return;
        };
        if let Err(problem) =
            rs_cam_core::settings::save_recent_projects(file, &paths.recent_projects)
        {
            tracing::warn!("the recent project list was not saved: {problem}");
        }
    }
}

impl eframe::App for RsCamApp {
    // eframe 0.34 made `ui` the required entry point (the old `update(ctx)`
    // is deprecated). We draw everything via panels nested in this root
    // `ui` with `show`, so the whole frame lives in `draw_frame`.
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.draw_frame(&ctx, ui, frame);
    }

    /// `ui_input`: append the synthetic events of the current step. eframe
    /// calls this before each pass, and also for a minimised window with
    /// no pass; the sequencer gives each step one time only, and the end
    /// of `draw_frame` spends it (`finish_ui_input_pass`).
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        #[cfg(feature = "mcp")]
        self.feed_ui_input(raw_input);
        #[cfg(not(feature = "mcp"))]
        let _ = raw_input;
    }
}

/// The eased camera write of a GUI view command (design A, C4): it starts
/// at the egui clock time and lasts `ui::tokens::MOTION_SLOW`.
pub(crate) fn eased_camera_write(ctx: &egui::Context) -> crate::state::camera::CameraWrite {
    crate::state::camera::CameraWrite::Eased {
        now: ctx.input(|i| i.time),
        duration: f64::from(crate::ui::tokens::MOTION_SLOW),
    }
}

impl RsCamApp {
    fn draw_frame(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // Intercept OS close button when there are unsaved changes
        // `[general] confirm_unsaved_quit` (default on) turns the guard off.
        let os_close_requested = ctx.input(|i| i.viewport().close_requested());
        if os_close_requested && self.controller.state().quit_needs_confirmation() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.unsaved_guard = Some(UnsavedGuard::Quit);
        }

        // Handle screenshot results from previous frame. An in-flight MCP
        // screenshot_gui request consumes the event (writes to its own
        // path + completes the deferred response); otherwise fall back to
        // the F12 save path (`[paths] screenshots`, else the current folder).
        let screenshot_dir = self
            .controller
            .state()
            .app_settings
            .paths
            .screenshots
            .clone();
        ctx.input(|i| {
            for event in &i.raw.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    #[cfg(feature = "mcp")]
                    if self.complete_mcp_gui_screenshot(image) {
                        continue;
                    }
                    Self::save_screenshot(image, screenshot_dir.as_deref());
                }
            }
        });

        // F12: request screenshot. During a camera move it waits for the
        // end (A C4, Q4), so the file holds the end pose.
        if ctx.input(|i| i.key_pressed(egui::Key::F12)) {
            let request = egui::UserData::default();
            if self.controller.state().camera.is_moving() {
                self.screenshot_after_motion = Some(request);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(request));
            }
        }

        crate::ui::automation::begin_frame(ctx);

        // G-LV.1: open the frame bracket, then run the same dispatch the
        // off-frame pump runs — `drain_compute_results`, `drain_mcp_requests`,
        // and the `screenshot_gui` pump, in that order, at the position those
        // three calls already occupied. In-frame ordering is unchanged;
        // `process_auto_regen` and `end_mcp_frame` stay where they are, below,
        // because moving them would reorder work relative to the UI pass.
        #[cfg(feature = "mcp")]
        self.begin_mcp_frame();
        self.pump_dispatch();

        // A C4: the camera move writes its pose for this frame before the
        // UI pass draws it. On the last frame it writes the end pose and
        // gives false, so that frame draws the end and asks for no more.
        let camera_moving = self
            .controller
            .state_mut()
            .camera
            .advance(ctx.input(|i| i.time));
        if !camera_moving && let Some(request) = self.screenshot_after_motion.take() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(request));
        }

        // Request repaint while MCP highlights are fading or notifications are active.
        #[cfg(feature = "mcp")]
        if !self.controller.state().gui.mcp_highlights.is_empty()
            || self.controller.active_notifications().next().is_some()
        {
            ctx.request_repaint();
        }

        // MCP heartbeat: while the MCP server is wired, keep a low-frequency
        // repaint scheduled so the request channel is drained within ~100 ms.
        // `drain_mcp_requests` only runs inside `update()`, and `update()` only
        // runs on a repaint — but the cross-thread `request_repaint()` from the
        // server thread (`McpServer::send_request`) does not reliably wake a
        // sleeping winit loop. Without this heartbeat, a request issued while
        // the GUI is idle (notably the one right after a long `run_simulation`,
        // once highlights/notifications have faded) stalls in the channel until
        // an OS event or an operator `/mcp` reconnect wakes the loop.
        #[cfg(feature = "mcp")]
        if self.mcp_receiver.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }

        // Re-upload when any UPLOAD-TIME overlay dial changes.
        //
        // P6 replaced two detectors with one. An upload-time flag is
        // consumed in `app/gpu_upload.rs`, which runs only when
        // `take_pending_upload()` fires, so such a flag with no trigger is a
        // control that does nothing until an unrelated event happens to fire
        // an upload. Two of the three dials had a detector each; the third —
        // the tool-profile ghost — never got one, and was a dead control for
        // its whole life (audit §3.6, fix §6.1). P6 also made five more
        // dials upload-time when it split the fixture buffer, so one
        // composite key is the shape that cannot leave a new dial behind.
        //
        // The key carries the WORKSPACE as well, because
        // `UiCommand::SwitchWorkspace` sets no pending upload of its own and
        // the fixture buffer's contents depend on the workspace's overlay
        // defaults (audit §3.3).
        let current_overlay_key = overlay_upload_key(self.controller.state());
        if current_overlay_key != self.last_overlay_upload_key {
            self.last_overlay_upload_key = current_overlay_key;
            self.controller.set_pending_upload();
        }
        // P4.4: re-upload the drawing, its selection states and the drill
        // markers when the selection report of the drawn toolpath changes
        // (an edit, a re-import, a setup or stock change, another
        // toolpath). The memo gives a new `Arc` per build, so the compare
        // is a pointer compare and a frame with no change uploads nothing.
        // The drill markers read `hole_selection`, a projection of the
        // same memo, so this one detector covers them too.
        if self
            .selection_report_detector
            .changed_in(self.controller.state())
        {
            self.controller.set_pending_upload();
        }
        // P4.4: the "Show me" flash ends at its time; the key above then
        // uploads once more without the flash colour.
        let now = ctx.input(|i| i.time);
        if let Some(flash) = &self.controller.state().viewport.selection_flash {
            if now >= flash.until {
                self.controller.state_mut().viewport.selection_flash = None;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                    (flash.until - now).max(0.0),
                ));
            }
        }

        // WP6: a properties panel applies its edit through one command
        // and cannot reach the controller. It raises a flag instead; the
        // work runs here, beside the two detectors above and before the
        // upload the first flag asks for.
        self.controller.discharge_panel_side_effects();

        if self.controller.take_pending_upload() {
            self.upload_gpu_data(frame);
        }
        // P4.5: the hover buffer, on a hover change only.
        if std::mem::take(&mut self.hover_upload_pending) {
            self.upload_hover_lines(frame);
        }
        // P4.6: the tab marks buffer, on a layout or drag change only.
        if std::mem::take(&mut self.tab_upload_pending) {
            self.upload_tab_lines(frame);
        }

        // Handle keyboard shortcuts (before UI to prevent conflicts)
        match self.controller.state().workspace {
            Workspace::Setup | Workspace::Toolpaths | Workspace::Readiness => {
                self.handle_keyboard_shortcuts(ctx);
            }
            Workspace::Simulation => self.handle_simulation_shortcuts(ctx),
        }

        // Menu bar (shown in all workspaces)
        {
            let (state, events) = self.controller.state_ref_and_events_mut();
            crate::ui::menu_bar::draw(ui, state, events);
        }

        // Workspace switcher bar (shown in all workspaces)
        egui::Panel::top("workspace_bar")
            .frame(
                egui::Frame::default()
                    .fill(crate::ui::tokens::SURFACE_RAISED)
                    .inner_margin(egui::Margin::symmetric(8, 2)),
            )
            .show(ui, |ui| {
                let (state, events) = self.controller.state_ref_and_events_mut();
                crate::ui::workspace_bar::draw(ui, state, events);
            });

        // Draw workspace-specific layout.
        //
        // WP24, operator ruling 2026-09-13 (§30 item 3): the full-screen
        // job placeholder is DELETED. Every route runs over a handle, and
        // the operator keeps the whole GUI during a run.
        //
        // What tells the operator a run is in flight is the progress row in
        // `ui::workspace_bar`, which also cancels it. One run at a time
        // stays the policy (§28 ruling 8), and the submit site refuses with
        // a toast rather than a log line.
        match self.controller.state().workspace {
            Workspace::Setup => self.draw_setup_layout(ui),
            Workspace::Toolpaths => self.draw_toolpath_layout(ui),
            Workspace::Simulation => self.draw_simulation_layout(ui),
            Workspace::Readiness => self.draw_readiness_layout(ui),
        }

        // Pre-flight checklist modal (shown on top of either layout)
        if self.controller.state().show_preflight {
            let (state, events) = self.controller.state_ref_and_events_mut();
            if !crate::ui::preflight::draw(ctx, state, events) {
                self.controller.state_mut().show_preflight = false;
            }
        }

        // Pin wizard (R4): "Set up pins…" or "Edit pins…" of the stock panel.
        if self.controller.state().panels.pin_wizard.is_some() {
            let (state, events) = self.controller.state_and_events_mut();
            crate::ui::pin_wizard::draw(ctx, state, events);
        }

        // Export wizard (Phase 5)
        if self.controller.state().show_export_wizard {
            let (state, events) = self.controller.state_ref_and_events_mut();
            crate::ui::export_wizard::draw(ctx, state, events);
        }

        // Multi-tool finishing planner (Phase U). Takes `&mut AppState`
        // because it edits its own dials in place — the same shape
        // `viewport_overlay` uses for the viewport toggles. Only the four
        // ACTIONS (open / preview / apply / close) go through events, and
        // nothing it does touches the project.
        {
            let (state, events) = self.controller.state_and_events_mut();
            crate::ui::multitool_planner::draw(ctx, state, events);
        }

        // The vendor cutting data window (W3i)
        if self.controller.state().vendor_data.is_some() {
            let (state, events) = self.controller.state_ref_and_events_mut();
            crate::ui::feeds::draw(ctx, state, events);
        }

        // Tool Library management modal
        if self.controller.state().tool_library_modal.is_some() {
            let (state, events) = self.controller.state_ref_and_events_mut();
            crate::ui::tool_library_modal::draw(ctx, state, events);
        }

        // Both the setup inspector and setup rail request this one persistent
        // confirmation; only its confirmed event can remove a setup.
        {
            let (state, events) = self.controller.state_ref_and_events_mut();
            crate::ui::setup_deletion_modal::draw(ctx, state, events);
        }

        // P4.8: the import dialog of a drawing.
        {
            let (state, events) = self.controller.state_and_events_mut();
            crate::ui::import_modal::draw(ctx, state, events);
        }

        // The generation plan's one question (R1). Its state lives on the
        // controller, not on `AppState`: the plan is the controller's, and
        // the answer starts it.
        if let Some(confirm) = self.controller.pending_plan_confirm().cloned() {
            use crate::ui::generation_resolution_modal::PlanResolutionChoice;
            match crate::ui::generation_resolution_modal::draw(ctx, &confirm) {
                Some(PlanResolutionChoice::UseRequired) => {
                    self.controller.accept_plan_resolution();
                }
                Some(PlanResolutionChoice::Cancel) => {
                    self.controller.cancel_plan_resolution();
                }
                None => {}
            }
        }

        // Machine Library management modal
        if self.controller.state().machine_library_open {
            let (state, events) = self.controller.state_ref_and_events_mut();
            crate::ui::machine_library_modal::draw(ctx, state, events);
        }

        // File ▸ Preferences. Takes `&mut AppState` because the window
        // edits its own draft in place, as the multi-tool planner does. Only
        // Apply goes through an event.
        if self.controller.state().preferences.is_some() {
            let (state, events) = self.controller.state_and_events_mut();
            crate::ui::preferences::draw(ctx, state, events);
        }
        // The cut-metric trace modal (operator request 2026-10-02). It
        // belongs to the Simulation workspace and closes when the workspace
        // changes.
        if self.controller.state().simulation.open_trace.is_some() {
            let (state, events) = self.controller.state_and_events_mut();
            if state.workspace == Workspace::Simulation {
                let parts = state.split_mut();
                crate::ui::sim_trace_modal::draw(ctx, parts.simulation, parts.session, events);
            } else {
                state.simulation.open_trace = None;
            }
        }

        // Keyboard shortcuts reference window
        if self.controller.state().show_shortcuts {
            let mut show = true;
            let scheme = self.controller.state().app_settings.display.mouse_scheme;
            crate::ui::shortcuts_window::draw(ctx, &mut show, scheme);
            if !show {
                self.controller.state_mut().show_shortcuts = false;
            }
        }

        self.handle_events(ctx);
        self.remember_recent_project();

        // Unsaved-changes confirmation dialog (shown on top of everything)
        self.show_unsaved_changes_dialog(ctx);

        // Load checkpoint mesh for backward scrubbing. During active pointer
        // scrubbing, defer this potentially large clone/remesh/upload until
        // release; `update_live_sim()` will catch the live stock up then.
        if self.pending_checkpoint_load
            && !self
                .controller
                .state()
                .simulation
                .playback
                .scrub_drag_active
        {
            self.pending_checkpoint_load = false;
            let move_idx = self.controller.state().simulation.playback.current_move;
            self.load_checkpoint_for_move(move_idx, frame);
        }

        // The load-warnings modal (DC7, defect F-4, ruling R31).
        //
        // This was a NON-MODAL window titled "Project Load Warnings". The
        // operator could leave it open over the workspace tab bar, where it
        // covered Setup, Toolpaths and Simulation, so navigation stopped. A
        // modal cannot be left anywhere: it is a thing you open, read and
        // close.
        //
        // The status bar carries the count and opens this, so the warnings
        // stay reachable after a close. The window could be dismissed once
        // and never reopened.
        if self.controller.show_load_warnings() {
            // The content box. It is centred and it never reaches the tab
            // bar at the top of the window.
            const MODAL_WIDTH: f32 = 420.0;
            const MODAL_MAX_LIST_HEIGHT: f32 = 280.0;

            // `NoticeStack` is the bounded renderer §4.11 was written for,
            // and this is one of its six consumers. A raw loop over a project
            // with 300 warnings drew 300 rows.
            let notices: Vec<Notice> = self
                .controller
                .load_warnings()
                .iter()
                .map(|w| Notice::new(Role::Caution, w.clone()))
                .collect();
            let expand_id = egui::Id::new("load_warnings_expanded");
            let expanded = ctx.data(|d| d.get_temp::<bool>(expand_id).unwrap_or(false));
            // The title is the same count the status bar states, so the two
            // surfaces cannot disagree about how many there are.
            let title = crate::ui::status_bar::warnings_label(notices.len());

            let modal = egui::Modal::new(egui::Id::new("load_warnings_modal"))
                .backdrop_color(crate::ui::tokens::SCRIM)
                .show(ctx, |ui| {
                    ui.set_max_width(MODAL_WIDTH);
                    let title = title.as_str();
                    let response = ui.label(crate::ui::components::text::display(title));
                    crate::ui::automation::record(ui, "project_load_warnings", &response, title);
                    ui.add_space(crate::ui::tokens::SPACE_3);
                    // Rule F: the container scrolls rather than clips.
                    let expand_clicked = egui::ScrollArea::vertical()
                        .max_height(MODAL_MAX_LIST_HEIGHT)
                        .show(ui, |ui| {
                            NoticeStack::new(notices).expanded(expanded).show(ui)
                        })
                        .inner;
                    ui.add_space(crate::ui::tokens::SPACE_3);
                    let close_clicked = ui
                        .add(crate::ui::components::Button::primary("Close"))
                        .clicked();
                    (expand_clicked, close_clicked)
                });

            let (expand_clicked, close_clicked) = modal.inner;
            if expand_clicked {
                ctx.data_mut(|d| d.insert_temp(expand_id, true));
            }
            if close_clicked || modal.should_close() {
                self.controller.set_show_load_warnings(false);
                ctx.data_mut(|d| d.insert_temp(expand_id, false));
            }
        }

        // G-D (§4): a refused interactive open, in the same modal frame.
        if let Some(refusal) = self.controller.load_refusal()
            && crate::ui::load_refusal_modal::draw(ctx, refusal)
        {
            self.controller.clear_load_refusal();
        }

        // Toast notifications (bottom-right corner)
        {
            self.controller.gc_notifications();
            let notifications: Vec<_> = self
                .controller
                .active_notifications()
                .map(|n| (n.message.clone(), n.severity))
                .collect();
            if !notifications.is_empty() {
                egui::Area::new(egui::Id::new("toast_notifications"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -12.0))
                    .show(ctx, |ui| {
                        ui.set_max_width(400.0);
                        // Q1, operator ruling 2026-09-14: the visible toast
                        // stack caps at four. This loop used to draw EVERY
                        // active notification, so a burst covered the corner
                        // of the product it floats over.
                        //
                        // Nothing about TTLs, severities or the
                        // `get_notifications` wire changes — this is a
                        // RENDERING bound, and `NoticeStack` applies §4.11's
                        // rules, so an ERROR toast still renders however many
                        // notices are queued ahead of it.
                        let notices: Vec<Notice> = notifications
                            .iter()
                            .map(|(message, severity)| {
                                let role = match severity {
                                    crate::controller::Severity::Info => Role::Info,
                                    crate::controller::Severity::Warning => Role::Caution,
                                    crate::controller::Severity::Error => Role::Danger,
                                };
                                Notice::new(role, message.clone())
                            })
                            .collect();
                        let _ = NoticeStack::new(notices).show(ui);
                    });
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
        }

        // Advance simulation playback
        if self.controller.state().simulation.playback.playing {
            let dt = ctx.input(|i| i.stable_dt);
            self.controller.state_mut().simulation.advance(dt);
            ctx.request_repaint();
        }

        if self.controller.state().workspace == Workspace::Simulation
            && self.controller.state().simulation.has_results()
        {
            // Update after UI/event handling and playback advancement so the
            // rendered tool matches the same move as the stock preview/full mesh.
            self.update_sim_tool_position(Some(&*frame));
            // Incremental stock simulation: update live heightmap to match current_move.
            // While a scrub stock request is open, ask for the frame that
            // drains its answer: the lane can go idle before the drain.
            if self.update_live_sim(Some(&*frame)) {
                ctx.request_repaint();
            }
        }

        self.controller.process_auto_regen();
        self.controller.process_reach_overlay();
        // P4.7: the flat faces of an STL that the selected toolpath needs.
        self.controller.process_model_faces();
        // SEL-2: the ray-pick BVH of each mesh model, after the faces.
        self.controller.process_model_pick_index();

        // G-LV.1: anything an MCP caller is still awaiting needs a FUTURE
        // frame to reach it — the compute drain, `generate_all`'s fixpoint
        // round handoff (`settle_generate_all_round` ->
        // `resume_generate_all_after_simulation`, both reached from
        // `drain_compute_results`), and the screenshot pump all live in this
        // function. The lane-activity check below covers the window where a
        // job is running; this covers the gap it cannot see — the round
        // boundary, where the lane has gone idle, the result is still in the
        // channel, and nothing has yet asked for the frame that would pick it
        // up. Stated once here rather than at each handoff site: a per-site
        // request is one refactor away from being forgotten, and this
        // condition is exactly "someone is still owed something". Phase O made
        // it ungated: a GUI-started `generate_all` ladder needs those same
        // frames and has no MCP slot at all.
        if self.controller.awaiting_deferred_completions() > 0 {
            ctx.request_repaint();
        }

        let active_lanes = self
            .controller
            .lane_snapshots()
            .into_iter()
            .any(|lane| lane.is_active() || lane.queue_depth > 0);
        // A C4 (G-LV.1): the camera asks for frames only while its move
        // runs. `camera_moving` is the `advance` answer of this frame; a move
        // that `handle_events` started after the advance (a key preset) asks
        // through `is_moving`, so its first sample draws on the next frame.
        let camera_moving = camera_moving || self.controller.state().camera.is_moving();
        if active_lanes || self.controller.state().simulation.playback.playing || camera_moving {
            ctx.request_repaint();
        }

        // G-LV.1 repro lever: minimise this window after N frames.
        //
        // This is the only way to park a Wayland surface from inside the
        // client, and therefore the only way to reproduce the 2026-08-07
        // incident without hiding or locking the operator's real desktop.
        // `Window::set_visible(false)` is a documented no-op on Wayland
        // (`winit-0.30.13 .../wayland/window/mod.rs:253-255`, and
        // `is_visible()` returns `None` at `:258-260` — which is also why
        // eframe's own invisible-window rescue never fires there).
        // `set_minimized(true)` does work (`:436-444`) and is ONE-WAY: winit
        // refuses to un-minimise on Wayland. That asymmetry is the incident,
        // not a limitation of the lever — it is why the ~9.5 h park that
        // blocked waves A-1 and A-2 had no observed unpark trigger.
        //
        // Unset in every normal session. Never wire this to a UI affordance.
        if let Some(remaining) = self.minimize_after_frames.as_mut() {
            if *remaining == 0 {
                self.minimize_after_frames = None;
                tracing::warn!(
                    "RS_CAM_MINIMIZE_AFTER_FRAMES: minimising the window now (G-LV.1 repro). On \
                     Wayland this is irreversible from inside the process."
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            } else {
                *remaining = remaining.saturating_sub(1);
                ctx.request_repaint();
            }
        }

        // `ui_input`: this pass took the current step of an in-flight
        // sequence; spend it. After the last settle frame the reply reads
        // this pass (open popup, keyboard focus).
        #[cfg(feature = "mcp")]
        self.finish_ui_input_pass(ctx);

        // Auto-screenshot mode: request on frame 3, save on frame 4, exit on frame 5
        if let Some(ref mut frame_count) = self.auto_screenshot_frame {
            *frame_count += 1;
            if *frame_count == 3 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                ctx.request_repaint();
            }
            if *frame_count >= 6 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }

        // G-LV.1: last statement in the frame. Closes the bracket
        // `drain_mcp_requests` opened, so `frame_loop.in_frame` covers the
        // whole body — a frame that spends 30 s inside a narration or a mesh
        // upload reports as BUSY, not as the parked window G-LV.1 is about.
        // Keep this last: anything after it runs outside the bracket and
        // would be misattributed.
        #[cfg(feature = "mcp")]
        self.end_mcp_frame();
    }
}

fn configure_theme(ctx: &egui::Context) {
    // The whole token set, both themes. `ui::tokens::apply` uses
    // `all_styles_mut`; the `set_visuals` / `set_global_style` pair this
    // replaced wrote one theme only (`DESIGN_SPEC.md` §10.3).
    crate::ui::tokens::apply(ctx);
    crate::ui::tokens::apply_fonts(ctx);
}

/// Push line-segment vertices approximating a circle in the XY plane at height `cz`.
fn push_circle_vertices(
    verts: &mut Vec<crate::render::LineVertex>,
    cx: f32,
    cy: f32,
    cz: f32,
    radius: f32,
    color: [f32; 3],
    segments: usize,
) {
    let step = std::f32::consts::TAU / segments as f32;
    for i in 0..segments {
        let a0 = i as f32 * step;
        let a1 = (i + 1) as f32 * step;
        verts.push(crate::render::LineVertex {
            position: [cx + radius * a0.cos(), cy + radius * a0.sin(), cz],
            color,
        });
        verts.push(crate::render::LineVertex {
            position: [cx + radius * a1.cos(), cy + radius * a1.sin(), cz],
            color,
        });
    }
}

/// Every upload-time overlay dial, in one comparable value — plus the two
/// inputs of the WP27 draw rule, which is consumed in the same pass.
///
/// The `PartialEq` derive is the whole mechanism: the frame loop compares
/// this frame's key with the last one and fires exactly one
/// `set_pending_upload()` when anything in it moved. Adding a dial to
/// `app/gpu_upload.rs` means adding a field here — a registry row that names
/// `OverlayMechanism::UploadTime` and is missing from this key is the defect
/// class the tool-profile ghost shipped with (audit §3.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one overlay toggle that changes the upload, and the key compares all of them"
)]
pub(crate) struct OverlayUploadKey {
    tool_profile: bool,
    obstacles: bool,
    /// K2: the obstacle highlight and the obstacle plane follow the
    /// selection: `(setup, None)` for a selected setup, `(setup,
    /// Some(obstacle))` for a selected obstacle. A pick sets
    /// `Selection::Obstacle` with no upload of its own, so without this
    /// field a pick of a second obstacle in the same setup kept the old
    /// highlight.
    obstacle_focus: Option<(
        crate::state::job::SetupId,
        Option<crate::state::job::ObstacleId>,
    )>,
    alignment_pins: bool,
    flip_axis: bool,
    pin_ghost: bool,
    /// The pin the stock panel marks; the upload rings its circle (P7).
    selected_pin: Option<usize>,
    /// The setup whose frame the fixture buffer is drawn in (C8). The rail
    /// selects a setup without an upload of its own, and the pin numbers,
    /// which paint every frame, must not move away from their circles.
    display_setup: Option<crate::state::job::SetupId>,
    datum: bool,
    span_filter: crate::state::viewport::SpanKindFilter,
    toolpath_color_mode: crate::state::viewport::ToolpathColorMode,
    stock_viz_mode: crate::state::simulation::StockVizMode,
    /// The fixture buffer's contents depend on the active setup, which the
    /// workspace can change, and `SwitchWorkspace` fires no upload itself.
    workspace: Workspace,
    /// WP27 — the viewport draws the selected toolpath only unless this is
    /// set. The Overlays row and the viewport-bar button both write it.
    show_all_toolpaths: bool,
    /// WP27 — the draw SET now depends on the selection, and 39 of the 40
    /// production selection writers fire no upload of their own. Same reason
    /// as the `workspace` field above: one field covers every writer, and no
    /// call site changes.
    ///
    /// `Selection` is not `Copy`, so the DERIVED toolpath id is stored here
    /// and never the enum.
    selected_toolpath: Option<crate::state::toolpath::ToolpathId>,
    /// Source vectors fall back to Simulation's current boundary when no
    /// operation is selected, so scrubbing must invalidate their upload.
    vector_source_toolpath: Option<crate::state::toolpath::ToolpathId>,
    /// P4.4: the three selection overlays of the drawing.
    selection_states: bool,
    open_path_ends: bool,
    boundary_outline: bool,
    /// P4.4: "Show me" flashes its items; the start and the end of the
    /// flash each upload once.
    selection_flash: bool,
    /// R5a: the model look. The wireframe slot builds in the upload
    /// (`gpu_upload.rs`), and `registry::set_display_mode` (the dock control
    /// and `set_ui_view display_mode`) fires no upload of its own, so
    /// without this field Wireframe drew nothing until an unrelated upload.
    display_mode: rs_cam_core::settings::DisplayMode,
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "projection: only the named variant(s) carry this (named: Selection::Setup, Selection::Obstacle); projection: only the named variant(s) carry this (named: Selection::Toolpath)"
)]
pub(crate) fn overlay_upload_key(state: &crate::state::AppState) -> OverlayUploadKey {
    OverlayUploadKey {
        tool_profile: state.viewport.show_tool_profile_preview,
        obstacles: state.viewport.show_obstacles,
        obstacle_focus: match *state.focus() {
            crate::state::selection::Selection::Setup(id) => Some((id, None)),
            crate::state::selection::Selection::Obstacle(id, obstacle) => {
                Some((id, Some(obstacle)))
            }
            _ => None,
        },
        alignment_pins: state.viewport.show_alignment_pins,
        flip_axis: state.viewport.show_flip_axis,
        pin_ghost: state.viewport.show_pin_ghost,
        selected_pin: state.panels.selected_pin,
        display_setup: crate::state::pin_view::active_display_setup(state.session(), state.focus())
            .map(|(_, id)| id),
        datum: state.viewport.show_datum,
        span_filter: state.viewport.span_kind_filter,
        toolpath_color_mode: state.viewport.toolpath_color_mode,
        stock_viz_mode: state.simulation.stock_viz_mode,
        workspace: state.workspace,
        show_all_toolpaths: state.viewport.show_all_toolpaths,
        selected_toolpath: match *state.focus() {
            crate::state::selection::Selection::Toolpath(id) => Some(id),
            _ => None,
        },
        vector_source_toolpath: crate::state::viewport::vector_source_toolpath(state),
        selection_states: state.viewport.show_selection_states,
        open_path_ends: state.viewport.show_open_path_ends,
        boundary_outline: state.viewport.show_boundary_outline,
        selection_flash: state.viewport.selection_flash.is_some(),
        display_mode: state.viewport.display_mode,
    }
}

#[cfg(test)]
mod tests {
    use super::overlay_upload_key;
    use rs_cam_core::settings::DisplayMode;

    /// R5a (live look round 5): a display mode change moves the upload key,
    /// so the frame loop fires the upload that builds the wireframe slot.
    #[test]
    fn a_display_mode_change_fires_the_upload() {
        let mut state = crate::state::AppState::new();
        let before = overlay_upload_key(&state);
        assert_ne!(state.viewport.display_mode, DisplayMode::Wireframe);
        state.viewport.display_mode = DisplayMode::Wireframe;
        assert_ne!(
            overlay_upload_key(&state),
            before,
            "Wireframe must fire an upload: its slot builds there"
        );
    }
}
