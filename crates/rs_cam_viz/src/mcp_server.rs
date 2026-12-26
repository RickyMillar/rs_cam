//! Embedded MCP server that runs inside the GUI process.
//!
//! Each tool method constructs an `McpRequestKind`, sends it to the GUI thread
//! via a channel, calls `request_repaint()` to wake the GUI, and awaits the
//! oneshot response.

use std::time::Duration;

use rmcp::handler::server::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Meta, ProgressNotificationParam, ServerInfo};
use rmcp::{Peer, RoleServer, ServerHandler, tool, tool_router};

use crate::compute::{GenerationControl, MemoryControl};
use crate::mcp_bridge::{
    CoreRequest, GuiWaker, McpReadCache, McpReadKind, McpRequest, McpRequestKind, PinSetRequest,
    ProgressUpdate, build_cancel_generation_response, build_generation_status_response,
};
use crate::ui_command::{
    GetCutTraceArgs, GetNotificationsArgs, GetUiWidgetsArgs, NoArgs, ScreenshotGuiArgs,
    ScreenshotSimulationArgs, ScreenshotToolpathArgs, SetUiViewArgs, SimJumpToMoveArgs,
    SimJumpToToolpathEndArgs, SimJumpToToolpathStartArgs, SimScrubToolpathArgs, UiCommand, UiQuery,
};

// Re-use parameter structs from the standalone MCP crate.
use rs_cam_mcp::server::{
    AddAlignmentPinParam, AddToolFromLibraryParam, AddToolParam, AddToolpathParam,
    AddToolpathViaGuiParam, ApplyFeedsParam, CollisionCheckParam, CompareRestWithFreshParam,
    CutTraceParam, EditToolpathSelectionParam, ExportParam, GenDebugTraceParam, GenerateAllParam,
    GenerateToolpathParam, GetNotificationsParam, GetUiWidgetsParam, ImportMachineSettingsParam,
    IndexParam, InspectSpansParam, ListModelItemsParam, ListRuleOffersParam, ListToolCatalogParam,
    LoadMachineFromLibraryParam, LoadProjectParam, ModelIdParam, MoveAlignmentPinsParam,
    OperationSchemaParam, PlaceAlignmentPatternParam, PlanMultitoolFinishingParam,
    PreviewTierMapParam, ReachMapParam, RemoveAlignmentPinParam, RemoveToolParam,
    RemoveToolpathParam, ReorderToolpathParam, SaveProjectParam, ScreenshotGuiParam,
    ScreenshotSimParam, ScreenshotToolpathParam, SelectionStatusParam, SetAlignmentPinsParam,
    SetBoundaryConfigParam, SetDressupConfigParam, SetDressupFieldParam, SetFeedModulationParam,
    SetMachineHeadParam, SetMachineKinematicsParam, SetRestAnalysisConfigParam,
    SetSetupRotationParam, SetSimulationResolutionParam, SetSpindleStrategyParam,
    SetStockConfigParam, SetStockSourceParam, SetToolParamInput, SetToolpathEnabledParam,
    SetToolpathFloorParam, SetToolpathHeightsParam, SetToolpathModelParam, SetToolpathParamInput,
    SetToolpathShoeParam, SetToolpathToolParam, SetUiViewParam, SimJumpToMoveParam,
    SimJumpToToolpathBoundaryParam, SimScrubToolpathParam, SimulationParam, TabLayoutParam,
    json_str,
};

/// The `get_ui_widgets` wire kind as the viz widget kind. The match is
/// exhaustive (F166), so a kind that one side gains does not compile.
fn widget_kind_of(p: rs_cam_mcp::server::UiWidgetKindParam) -> crate::ui::automation::WidgetKind {
    use crate::ui::automation::WidgetKind;
    use rs_cam_mcp::server::UiWidgetKindParam;
    match p {
        UiWidgetKindParam::Menu => WidgetKind::Menu,
        UiWidgetKindParam::MenuItem => WidgetKind::MenuItem,
        UiWidgetKindParam::Tab => WidgetKind::Tab,
        UiWidgetKindParam::Dropdown => WidgetKind::Dropdown,
        UiWidgetKindParam::DropdownItem => WidgetKind::DropdownItem,
        UiWidgetKindParam::Drawer => WidgetKind::Drawer,
        UiWidgetKindParam::Button => WidgetKind::Button,
        UiWidgetKindParam::Row => WidgetKind::Row,
        UiWidgetKindParam::RowMenu => WidgetKind::RowMenu,
        UiWidgetKindParam::Segmented => WidgetKind::Segmented,
        UiWidgetKindParam::Field => WidgetKind::Field,
        UiWidgetKindParam::Modal => WidgetKind::Modal,
    }
}

/// The `ui_input` wire actions as sequencer actions. Each match is
/// exhaustive (F166), so a wire variant that has no sequencer form does not
/// compile.
fn ui_input_args(param: rs_cam_mcp::server::UiInputParam) -> crate::ui_command::UiInputArgs {
    use crate::app::synthetic_input::{DEFAULT_SETTLE_FRAMES, InputAction};
    use rs_cam_mcp::server::{KeyParam, ModifiersParam, PointerButtonParam, UiInputActionParam};

    fn button(b: Option<PointerButtonParam>) -> egui::PointerButton {
        match b {
            None | Some(PointerButtonParam::Left) => egui::PointerButton::Primary,
            Some(PointerButtonParam::Right) => egui::PointerButton::Secondary,
            Some(PointerButtonParam::Middle) => egui::PointerButton::Middle,
        }
    }
    fn modifiers(m: Option<ModifiersParam>) -> egui::Modifiers {
        let ModifiersParam { ctrl, shift, alt } = m.unwrap_or_default();
        let ctrl = ctrl.unwrap_or(false);
        egui::Modifiers {
            alt: alt.unwrap_or(false),
            ctrl,
            shift: shift.unwrap_or(false),
            mac_cmd: false,
            command: ctrl,
        }
    }
    fn key(k: KeyParam) -> egui::Key {
        match k {
            KeyParam::Escape => egui::Key::Escape,
            KeyParam::Enter => egui::Key::Enter,
            KeyParam::Tab => egui::Key::Tab,
            KeyParam::Space => egui::Key::Space,
            KeyParam::Backspace => egui::Key::Backspace,
            KeyParam::Delete => egui::Key::Delete,
            KeyParam::ArrowUp => egui::Key::ArrowUp,
            KeyParam::ArrowDown => egui::Key::ArrowDown,
            KeyParam::ArrowLeft => egui::Key::ArrowLeft,
            KeyParam::ArrowRight => egui::Key::ArrowRight,
            KeyParam::Home => egui::Key::Home,
            KeyParam::End => egui::Key::End,
            KeyParam::PageUp => egui::Key::PageUp,
            KeyParam::PageDown => egui::Key::PageDown,
        }
    }

    let actions = param
        .actions
        .into_iter()
        .map(|action| match action {
            UiInputActionParam::Move { x, y } => InputAction::Move {
                pos: egui::pos2(x, y),
            },
            UiInputActionParam::Click {
                x,
                y,
                button: b,
                count,
                modifiers: m,
            } => InputAction::Click {
                pos: egui::pos2(x, y),
                button: button(b),
                count: count.unwrap_or(1),
                modifiers: modifiers(m),
            },
            UiInputActionParam::Drag {
                from: [from_x, from_y],
                to: [to_x, to_y],
                button: b,
            } => InputAction::Drag {
                from: egui::pos2(from_x, from_y),
                to: egui::pos2(to_x, to_y),
                button: button(b),
            },
            UiInputActionParam::Scroll { x, y, dx, dy } => InputAction::Scroll {
                pos: egui::pos2(x, y),
                delta: egui::vec2(dx, dy),
            },
            UiInputActionParam::Key {
                key: k,
                modifiers: m,
            } => InputAction::Key {
                key: key(k),
                modifiers: modifiers(m),
            },
            UiInputActionParam::Text { text } => InputAction::Text { text },
            UiInputActionParam::Wait { frames } => InputAction::Wait { frames },
        })
        .collect();
    crate::ui_command::UiInputArgs {
        actions,
        settle_frames: param.settle_frames.unwrap_or(DEFAULT_SETTLE_FRAMES),
    }
}

/// How long a cheap read waits for the GUI frame loop before falling back to
/// the published snapshot.
///
/// A/M12 gate: `list_toolpaths` must answer in < 1 s. 750 ms leaves headroom
/// for the fallback render.
///
/// **C6 (2026-08-06): this deadline no longer depends on lane activity.** It
/// used to apply only while a toolpath generation was in flight, on the
/// assumption that the generation was the only thing that could hold the
/// frame loop. It is not: `drain_mcp_requests` handles every drained request
/// in one frame on the egui main thread, so a long `narrate_toolpath` or
/// `get_cut_trace` stalls the loop with the lane **idle** — and in that state
/// all five cheap reads took the unbounded path and blocked for the full
/// narration. That hole is H2.6's actual subject
/// (`planning/review_2026-08-04/FINISHING_OPEN_DEFECTS_EVIDENCE.md` §3.D.1).
/// The guarantee is now what agents were always told it was: a cheap read
/// answers within a second, whatever the GUI is doing.
const BUSY_READ_DEADLINE: Duration = Duration::from_millis(750);

/// Embedded MCP server that forwards requests to the GUI thread.
///
/// **A/M12 — two doors, on purpose.** Almost everything here still goes
/// through `request_tx`, which the egui main thread drains once per repaint in
/// `RsCamApp::drain_mcp_requests` and handles strictly sequentially. That
/// single-threaded, frame-driven dispatch — not any lock over
/// `ProjectSession`, and not the rmcp transport (which spawns a task per
/// inbound request) — is what serialized every MCP call behind a 40-minute
/// `generate_all` on 2026-07-30. The escape hatches therefore do NOT use it:
/// `cancel_generation` and `generation_status` are answered from
/// [`GenerationControl`] on this thread, and the cheap no-argument reads fall
/// back to [`McpReadCache`] when the frame loop misses [`BUSY_READ_DEADLINE`].
#[derive(Clone)]
pub struct EmbeddedCamServer {
    request_tx: std::sync::mpsc::Sender<McpRequest>,
    egui_ctx: egui::Context,
    /// Cancel + observe the toolpath lane without the GUI frame loop.
    generation: GenerationControl,
    /// Last-published read payloads, for answering during a stalled frame loop.
    reads: McpReadCache,
    /// Read the memory budget without the GUI frame loop
    /// (`generation_status`). Detached until [`Self::with_memory`].
    memory: MemoryControl,
    /// G-LV.1: the wakeup that survives a park. `None` in tests and in any
    /// caller that has no event loop to wake — the server then behaves
    /// exactly as it did before B-4.
    waker: Option<GuiWaker>,
    /// Who the requests of this server come from.
    author: crate::mcp_bridge::RequestAuthor,
}

impl EmbeddedCamServer {
    pub fn new(
        request_tx: std::sync::mpsc::Sender<McpRequest>,
        egui_ctx: egui::Context,
        generation: GenerationControl,
        reads: McpReadCache,
    ) -> Self {
        Self {
            request_tx,
            egui_ctx,
            generation,
            reads,
            memory: MemoryControl::detached(),
            waker: None,
            author: crate::mcp_bridge::RequestAuthor::default(),
        }
    }

    /// Name the author of the requests of this server. The browser door of
    /// the web host takes [`crate::mcp_bridge::RequestAuthor::User`].
    #[must_use]
    pub fn with_author(mut self, author: crate::mcp_bridge::RequestAuthor) -> Self {
        self.author = author;
        self
    }

    /// Attach the event-loop wakeup (G-LV.1). Kept off [`Self::new`] so the
    /// twelve escape-hatch sentries, which construct a server against a
    /// deliberately stalled GUI, are untouched by this change.
    #[must_use]
    pub fn with_waker(mut self, waker: GuiWaker) -> Self {
        self.waker = Some(waker);
        self
    }

    /// Attach the memory budget of the compute backend. Kept off
    /// [`Self::new`] for the same reason as [`Self::with_waker`]; a server
    /// without it reports no limit and nothing reserved.
    #[must_use]
    pub fn with_memory(mut self, memory: MemoryControl) -> Self {
        self.memory = memory;
        self
    }

    pub fn into_tool_router() -> ToolRouter<Self> {
        Self::tool_router()
    }

    /// Send a request to the GUI and await the response (no progress tracking).
    async fn send_request(&self, kind: McpRequestKind) -> Result<String, String> {
        let (response_tx, response_rx) = tokio::sync::oneshot::channel();
        let request = McpRequest {
            kind,
            response_tx,
            progress_tx: None,
            author: self.author,
        };
        self.request_tx
            .send(request)
            .map_err(|e| format!("Failed to send MCP request: {e}"))?;
        self.wake_gui();
        match response_rx.await {
            Ok(resp) => resp.result,
            Err(e) => Err(format!("MCP response channel closed: {e}")),
        }
    }

    /// Ask the GUI to run a frame, and record that something is now waiting
    /// on it.
    ///
    /// **G-LV.1 — the repaint is necessary and not sufficient.** Every
    /// enqueue path calls this, so no request ever sits in the channel for
    /// want of asking. But a repaint *request* is only a request: on Wayland
    /// a hidden or occluded surface receives no compositor frame callbacks,
    /// winit therefore never emits `RedrawRequested`, and the loop parks
    /// with the request pending forever (see [`FrameLoopBeat`] for the
    /// citation). The counter is what survives that: it is how
    /// `generation_status` and `cancel_generation` can tell a caller their
    /// work is stranded rather than finished.
    ///
    /// **B-4 added the second wakeup, and it is the one that works.** The
    /// `request_repaint()` below is kept exactly as it was — it is the whole
    /// path on a visible window, and `every_mcp_enqueue_requests_a_repaint`
    /// pins it — but under a park it is not merely ineffective, it is not
    /// even *sent*: see [`GuiWaker`] for egui's dedup. The waker goes
    /// straight to the event loop through a channel the compositor has no
    /// say in, so `about_to_wait` runs and the off-frame pump drains this
    /// request without a frame.
    fn wake_gui(&self) {
        self.reads.frame_loop().record_sent();
        self.egui_ctx.request_repaint();
        if let Some(waker) = self.waker.as_ref() {
            self.reads.frame_loop().record_wakeup();
            waker();
        }
    }

    /// A/M12 + C6: a cheap, no-argument read that **cannot** be trapped
    /// behind anything the GUI thread is doing.
    ///
    /// The GUI round-trip always races [`BUSY_READ_DEADLINE`]; if the frame
    /// loop loses, the answer comes from the last snapshot the GUI published,
    /// wrapped so the caller can never mistake a snapshot for a live read.
    /// When the frame loop answers in time — the overwhelmingly common case,
    /// since these five reads are O(1) once the loop reaches them — the
    /// payload is the live one, byte for byte as before.
    ///
    /// **C6 changed the condition, not the mechanism.** The deadline used to
    /// be armed only while the toolpath lane was active, so a frame loop
    /// stalled by a long READ (lane idle) blocked every cheap read for the
    /// full duration. Nothing about the busy path moved; the idle path
    /// stopped being a special case.
    async fn cheap_read(&self, kind: McpRequestKind, cached: McpReadKind) -> String {
        let (response_tx, response_rx) = tokio::sync::oneshot::channel();
        let request = McpRequest {
            kind,
            response_tx,
            progress_tx: None,
            author: self.author,
        };
        if let Err(e) = self.request_tx.send(request) {
            return Self::format_result(Err(format!("Failed to send MCP request: {e}")));
        }
        self.wake_gui();

        // Dropping `response_rx` on timeout is safe and already the house
        // pattern: every GUI-side resolution is `let _ = sender.send(..)`, and
        // this oneshot is not shared with any other call.
        match tokio::time::timeout(BUSY_READ_DEADLINE, response_rx).await {
            Ok(Ok(resp)) => Self::format_result(resp.result),
            Ok(Err(e)) => Self::format_result(Err(format!("MCP response channel closed: {e}"))),
            Err(_elapsed) => self.snapshot_fallback(cached),
        }
    }

    /// Render the stalled-frame-loop answer for a cheap read.
    fn snapshot_fallback(&self, cached: McpReadKind) -> String {
        let lane = self.generation.snapshot();
        // C6: the fallback is now reachable with the lane IDLE, so the text
        // must not assert a generation that is not running. A stalled frame
        // loop with nothing generating means a long in-band read is holding
        // it — which is the case this deadline was widened to cover, and
        // saying "a generation is in flight" there would be a lie an agent
        // would then act on.
        // G-LV.1 added a third case, and it has to come first: a frame loop
        // that has not run at all is not "busy", and telling the caller to
        // wait for a long read that is not running would send them to wait
        // out a stall that never ends on its own.
        let frame_loop = self.reads.frame_loop();
        let stall_reason = if frame_loop.is_parked() {
            // B-4: this text used to end "...will advance until it is visible
            // again", which stopped being true the moment dispatch came off
            // the paint path. A parked window now costs pixels, not answers,
            // and saying otherwise would send an agent to fix a window when
            // its call is simply slow.
            " because the GUI is not PAINTING — see `frame_loop` below; a hidden, \
             occluded or screen-locked window gets no compositor frame callbacks. \
             Dispatch no longer depends on that: MCP requests and generate_all round \
             handoffs are pumped from the event loop (`frame_loop.pumps`), so this \
             read should have been answered live and something else is holding the \
             GUI thread. What a non-painting window genuinely cannot do is produce \
             pixels — `screenshot_gui` will refuse. To restore rendering, make the \
             window visible, or relaunch with WAYLAND_DISPLAY unset so winit picks \
             X11/XWayland where redraws are client-driven"
        } else if lane.is_active() {
            " because a toolpath generation is in flight"
        } else {
            " and no generation is running — a long in-band read (narrate_toolpath, \
             get_cut_trace, get_tool_load_report) is holding the frame loop"
        };
        let in_flight = serde_json::json!({
            "toolpath_index": lane.active_toolpath_index,
            "toolpath_id": lane.active_toolpath_id,
            "job": lane.current_job,
            "stage": lane.current_phase,
            "elapsed_s": lane.elapsed().map(|d| d.as_secs_f64()),
        });
        let tool = cached.tool_name();
        match self.reads.get(cached) {
            Some((payload, age)) => {
                let data = serde_json::from_str::<serde_json::Value>(&payload)
                    .unwrap_or(serde_json::Value::String(payload));
                json_str(serde_json::json!({
                    "ok": true,
                    "served_from": "snapshot",
                    "snapshot_age_s": age.as_secs_f64(),
                    "summary": format!(
                        "The GUI frame loop did not answer {tool} within {} ms{}. This is \
                         the last snapshot it published, {:.1} s ago — a lagging view, not \
                         a live read. `generation_status` is always live; \
                         `cancel_generation` always answers.",
                        BUSY_READ_DEADLINE.as_millis(),
                        stall_reason,
                        age.as_secs_f64(),
                    ),
                    "generation_in_flight": in_flight,
                    "data": data,
                }))
            }
            None => json_str(serde_json::json!({
                "ok": false,
                "served_from": "nothing",
                "error": format!(
                    "{tool} could not be answered: the GUI frame loop did not respond{} \
                     and has never published a snapshot (no frame has completed since \
                     startup). Use `generation_status` for live lane state, or \
                     `cancel_generation` to stop a running job.",
                    stall_reason,
                ),
                "generation_in_flight": in_flight,
            })),
        }
    }

    /// Send a request to the GUI and forward progress notifications to the MCP
    /// client while awaiting the final response, optionally bounded by a
    /// wall-clock `timeout`.
    ///
    /// On timeout this method does not cancel anything — the GUI-side
    /// compute keeps running untouched, and this call simply stops
    /// *waiting* for it, returning a `still_running_response()` instead.
    /// `response_rx` (and `progress_rx`) are then dropped: every GUI-side
    /// resolution already goes through `let _ = sender.send(...)` (see
    /// `notify_mcp_toolpath_complete` / `mcp_generate_all` in
    /// `app/mcp.rs`), so the real completion arriving later is a silent
    /// no-op send into a channel nobody is listening on anymore — it is
    /// never delivered to a subsequent, unrelated call because each call
    /// to this method owns a fresh oneshot/mpsc pair.
    async fn send_with_progress(
        &self,
        kind: McpRequestKind,
        meta: Meta,
        // `None` = no client to notify. Only an integration test passes it:
        // an rmcp `Peer` cannot be constructed outside a live service, and
        // the A/M12 gate requires driving generate -> status -> cancel over
        // this surface rather than the library API underneath it.
        peer: Option<Peer<RoleServer>>,
        timeout: Option<Duration>,
    ) -> Result<String, String> {
        let (response_tx, response_rx) = tokio::sync::oneshot::channel();
        let (progress_tx, mut progress_rx) = tokio::sync::mpsc::channel::<ProgressUpdate>(32);

        let request = McpRequest {
            kind,
            response_tx,
            progress_tx: Some(progress_tx),
            author: self.author,
        };

        self.request_tx
            .send(request)
            .map_err(|e| format!("Failed to send MCP request: {e}"))?;
        self.wake_gui();

        // No `timeout` becomes a deadline that never resolves, so the
        // branch below is simply never the `select!` winner — avoids both
        // an `Option` inside the loop and any risk of `Instant` overflow
        // from stand-in "very large" sleep durations.
        let deadline = async move {
            match timeout {
                Some(d) => tokio::time::sleep(d).await,
                None => std::future::pending::<()>().await,
            }
        };
        let mut deadline = std::pin::pin!(deadline);

        // Forward progress notifications to the client only when the
        // caller supplied a progress token; the `if` guard keeps the
        // branch disabled (never polled) otherwise, matching the previous
        // no-token fast path.
        let progress_token = meta.get_progress_token().filter(|_| peer.is_some());
        let mut resp_rx = std::pin::pin!(response_rx);
        loop {
            tokio::select! {
                Some(update) = progress_rx.recv(), if progress_token.is_some() => {
                    if let (Some(token), Some(peer)) = (&progress_token, peer.as_ref()) {
                        let _ = peer.notify_progress(ProgressNotificationParam {
                            progress_token: token.clone(),
                            progress: update.progress,
                            total: update.total,
                            message: Some(update.message),
                        }).await;
                    }
                }
                result = &mut resp_rx => {
                    return match result {
                        Ok(resp) => resp.result,
                        Err(e) => Err(format!("MCP response channel closed: {e}")),
                    };
                }
                () = &mut deadline => {
                    return Ok(Self::still_running_response(timeout));
                }
            }
        }
    }

    /// Build the `status: "running"` response returned by `send_with_progress`
    /// when a caller-supplied `timeout_s` elapses before the GUI compute
    /// finishes. `ok: true` because nothing failed — the generate simply
    /// outlived the caller's wait budget and continues in the background.
    fn still_running_response(timeout: Option<Duration>) -> String {
        let waited = timeout.map(|d| d.as_secs()).unwrap_or(0);
        json_str(serde_json::json!({
            "ok": true,
            "status": "running",
            "summary": format!(
                "Still running after the {waited}s wait budget. Generation was NOT \
                 cancelled and continues in the background. Use generation_status for \
                 the in-flight toolpath index, stage and elapsed time; list_toolpaths \
                 for the per-op picture (served from a snapshot while the GUI is \
                 busy); cancel_generation to abort. All three answer within a second \
                 whatever the generation is doing. Avoid re-issuing the same \
                 generate_toolpath (same index) or generate_all call while this one is \
                 still in flight — resubmitting a toolpath that's already being \
                 generated cancels and restarts its in-flight job instead of checking \
                 on it."
            ),
        }))
    }

    /// Format a result into the final tool return string.
    fn format_result(result: Result<String, String>) -> String {
        match result {
            Ok(s) => s,
            Err(e) => {
                // Compact, matching `json_str` — Checkpoint L-4.
                let err_json = serde_json::json!({"error": e});
                serde_json::to_string(&err_json)
                    .unwrap_or_else(|_| format!("{{\"error\": \"{e}\"}}"))
            }
        }
    }
}

#[tool_router]
impl EmbeddedCamServer {
    // ── Read tools ───────────────────────────────────────────────────

    #[tool(
        name = "project_summary",
        description = "Get project summary: name, stock dimensions, setup count, toolpath count, tools, and the project verdict of the GUI: `verdict` (one of `act_on`, `blocked`, `stale`, `not_generated`, `working`, `notes`, `clear`, `off`), `verdict_line` (the GUI headline) and `counts` (`ops_enabled`, `ops_current`, `ops_blocked`, `ops_stale`, `ops_not_generated`, `to_act_on`, `notes`, `by_danger`). Answers within 1s even while a generation is in flight — if the GUI is busy you get the last published snapshot under `served_from: \"snapshot\"` with its age."
    )]
    pub async fn project_summary(&self) -> String {
        self.cheap_read(McpRequestKind::ProjectSummary, McpReadKind::ProjectSummary)
            .await
    }

    #[tool(
        name = "list_toolpaths",
        description = "List all toolpaths with name, operation type, enabled status, and tool. Each row carries `verdict` (the GUI verdict of the op, the words of `project_summary.verdict`) and `verdict_line` (the GUI row line), `run_state` and `next_action`. Answers within 1s even while a generation is in flight — if the GUI is busy you get the last published snapshot under `served_from: \"snapshot\"` with its age. For live in-flight detail use `generation_status`."
    )]
    pub async fn list_toolpaths(&self) -> String {
        self.cheap_read(McpRequestKind::ListToolpaths, McpReadKind::ListToolpaths)
            .await
    }

    #[tool(
        name = "list_tools",
        description = "List all tools with type and dimensions"
    )]
    async fn list_tools(&self) -> String {
        Self::format_result(self.send_request(McpRequestKind::ListTools).await)
    }

    #[tool(
        name = "list_tool_library",
        description = "Top level of the tool-library drill-down: list the reusable catalogs in the user's library (~/.config/rs_cam/tools/*.toml), each with its tool count and the tool types it contains. Cheap and small. Then dig into a catalog with `list_tool_catalog` to see its tools, and import one with `add_tool_from_library`. Does NOT require a loaded project."
    )]
    async fn list_tool_library(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::ListToolLibrary(NoArgs)))
                .await,
        )
    }

    #[tool(
        name = "list_tool_catalog",
        description = "Drill into one tool-library catalog (from `list_tool_library`) and list its tools as compact rows: 0-based `index`, name, type, diameter, flutes, cutting length, relevant angle, and shank diameter. Pick one (check geometry against the model + machine shank limit), then call `add_tool_from_library` with this catalog name and the row's `index`."
    )]
    async fn list_tool_catalog(
        &self,
        Parameters(ListToolCatalogParam { catalog }): Parameters<ListToolCatalogParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::ListToolCatalog(catalog)))
                .await,
        )
    }

    #[tool(
        name = "list_setups",
        description = "List all setups in the loaded project with name, face orientation, toolpath indices, obstacles (K1: each with its id, name, enabled, clearance and geometry in the setup frame) and stock_changes (each change with its id, op, geometry, material and the volume the last simulation measured)"
    )]
    async fn list_setups(&self) -> String {
        Self::format_result(self.send_request(McpRequestKind::ListSetups).await)
    }

    #[tool(
        name = "get_toolpath_params",
        description = "Get operation parameters for a toolpath by index. `feeds_lock` (`feed`, `spindle` or `chipload`, default `chipload`) names the value the GUI Passes tab holds when the operator edits one of feed, spindle speed and chipload."
    )]
    async fn get_toolpath_params(
        &self,
        Parameters(IndexParam { index }): Parameters<IndexParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::GetToolpathParams { index })
                .await,
        )
    }

    #[tool(
        name = "get_operation_schema",
        description = "Returns the full param schema for one operation kind without needing a toolpath: every settable field with its JSON type, whether it is Optional, the default value, and (when known) the valid range or enum variants. Use this BEFORE `add_toolpath` / `set_toolpath_param` when you are not already familiar with the operation's params. Supported `operation_type` values match `add_toolpath`."
    )]
    async fn get_operation_schema(
        &self,
        Parameters(OperationSchemaParam { operation_type }): Parameters<OperationSchemaParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::GetOperationSchema {
                operation_type: operation_type.into(),
            })
            .await,
        )
    }

    #[tool(
        name = "get_ui_view",
        description = "The view state an agent cannot see on screen: focus kind and id, toolpath index, workspace, pick mode, highlighted toolpath, camera pose. Returns {selection: {kind (none, stock, post, machine, model, tool, setup, obstacle, toolpath), id, toolpath_index, workspace, pick {toolpath_index, target, kinds} or null, highlighted_toolpath}, camera: {target, distance, yaw_deg, pitch_deg, projection, fov_deg, view_preset or null, fit: null}, display_mode (wireframe, shaded, shaded_with_edges)}. It reads the same focus summary and camera echo as the set_ui_view reply, so a camera echo can be sent back as set_ui_view camera.pose to restore the view. Read only."
    )]
    async fn get_ui_view(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::GetUiView(NoArgs)))
                .await,
        )
    }

    #[tool(
        name = "get_ui_widgets",
        description = "The widgets the GUI recorded in its LAST PAINTED frame, so ui_input can click one without a typed coordinate: each menu and menu item, workspace and inspector tab, drop-down list, drawer, rail row and its row menu, dock button, segmented control, field row and modal control. Returns {screen {width, height} in logical points, pixels_per_point, workspace (setup, toolpaths, simulation, readiness), total, truncated, widgets: [{id, label, kind, rect [x0,y0,x1,y1] in logical points, enabled, open (true or false for a menu, a drop-down list, a drawer or a rail row with a tree; else null)}]}, in paint order. An id is a stable dotted path, for example menu.file, menu.file.save_job, tab.workspace.setup, inspector.tab.passes, rail.setup.tools.add, linking.entry_style, dock.guides. A second widget with an id the frame already holds takes the suffix #2. The items of a menu or a drop-down list are recorded only while it is open: click the rect centre with ui_input, then call get_ui_widgets again. `kind` (menu, menu_item, tab, dropdown, dropdown_item, drawer, button, row, row_menu, segmented, field, modal) and `id_prefix` filter the list; the list is capped (truncated: true) and a filter gives the rest. The rect is the visible part of the widget (clipped by its scroll area), so its centre is on the widget. Read only."
    )]
    async fn get_ui_widgets(
        &self,
        Parameters(GetUiWidgetsParam { kind, id_prefix }): Parameters<GetUiWidgetsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::GetUiWidgets(
                GetUiWidgetsArgs {
                    kind: kind.map(widget_kind_of),
                    id_prefix,
                },
            )))
            .await,
        )
    }

    #[tool(
        name = "get_diagnostics",
        description = "Project diagnostics. Read the `triage` block FIRST — it is the bounded, severity-ordered answer to 'what should I act on?' (safety, then actions, then capped advisories); `issue_count` beside it is a different, unbounded population. `per_toolpath` rows are the core ToolpathDiagnostic — move/cutting/rapid distances, `op_kind`, per-toolpath `collision_count` and `rapid_collision_count`, and the report-only generation-finding areas (`truncated_core_mm2`, `untouched_material_mm2`, `reached_uncut_estimate_mm2`, `unmachined_band_area_mm2`, `tip_float_points`, `max_tip_float_mm`) and the C2 shallow-band decomposition telemetry `monotone_cells` (the whole object or `null`; its `membership_fallbacks` / `empty_fallbacks` name regions that emitted the pre-C2 undivided raster) — plus the GUI lane columns `status` / `error` / `awaiting_prior_stock` / `stale`. On every finding area `null` means NOT MEASURED and 0.0 means measured and clean; never coerce one to the other. Also carries project air-cut percentages under both named denominators and collision counts. The top-level keys are the core ProjectDiagnostics (the same report the CLI summary reads), so `verdicts` carries the severity-ranked per-finding list (`severity`, `kind`, `headline`, `offender_toolpath_ids`, `fix_hint`, `evidence`). `verdict` is the one project verdict the GUI and the CLI read (`act_on`, `blocked`, `stale`, `not_generated`, `working`, `notes`, `clear` or `off`), `verdict_line` is the GUI headline, and `counts` holds the op and finding counts of that verdict. The cut-trace figures (`total_runtime_s`, `air_cut_pct_of_total_runtime`, `air_cut_pct_of_cutting_time`, `average_engagement`, and every `triage.counts` tally) are `null` (NOT MEASURED) when the simulation kept no cut trace; `cut_metrics_not_measured` then names the reason. Every simulation (GUI, `run_simulation`, CLI) captures the trace, so a null figure means no simulation has run or the result holds no trace."
    )]
    async fn get_diagnostics(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::GetDiagnostics(NoArgs)))
                .await,
        )
    }

    #[tool(
        name = "narrate_toolpath",
        description = "Return a concise prose narration of one generated toolpath: Z-level structure, perimeter-sweep estimates, suspicious large arcs, peak axial DOC, and air-cut percentage. Prefer this first for agent debugging before raw traces/screenshots. Run generate_toolpath first; run_simulation first for DOC/air-cut metrics. COST: this runs on the GUI thread and scales with move count. Timed on an idle lane (2026-08-06): 4 ms on a 12.6k-move scallop pass with a 70k-sample cut trace. The \"~12 min\" figure previously quoted here was a single wall-clock observation taken DURING a 40-minute generate_all, i.e. mostly queue time, and has been retired. Other GUI-served calls do queue behind this one; `generation_status` and `cancel_generation` are unaffected, and the five cheap no-argument reads now fall back to a published snapshot rather than blocking."
    )]
    async fn narrate_toolpath(
        &self,
        Parameters(IndexParam { index }): Parameters<IndexParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::NarrateToolpath { index })
                .await,
        )
    }

    #[tool(
        name = "recommend_clearing_strategy",
        description = "Strategy advisor: for the Adaptive3d roughing toolpath at `index`, compare clearing strategies (ContourParallel vs GeodesicAdaptive) by planning each at its load-limited (Suggest-backed-off) params and timing it through the acceleration-aware cycle-time integrator at the machine's effective kinematics. Returns the recommended strategy, the binding regime (tool-/machine-limited) as the human-readable why, every candidate ranked by wall-clock seconds, and the speed margin. KEY: it ranks the candidates by wall-clock time at the MACHINE ACCELERATION, not by the load regime alone. Only applies to Adaptive3d ops. HEAVY: it plans one toolpath per candidate, so expect ~30-60 s. It runs on its own compute lane and holds no session, so the GUI stays usable while it computes; this call still waits for the answer."
    )]
    async fn recommend_clearing_strategy(
        &self,
        Parameters(IndexParam { index }): Parameters<IndexParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::RecommendClearingStrategy { index })
                .await,
        )
    }

    #[tool(
        name = "get_suggest_rationale",
        description = "Run combined-Suggest against the toolpath at `index` and return the structured rationale tree explaining every parameter the orchestrator backed off or rewrote: DPP deflection back-off, runtime stepover floor, plunge-entry warnings, chipload-target feed lift, etc. Each entry carries param + reason + from/to values + a human-readable headline. `basis` gives the vendor support of the recipe as {headline, detail}: vendor-backed, formula only, refused, or an extrapolated G1 size claim whose detail states the scale, the rule, the valid range and the spread; `basis.hardness` is {headline, detail} when the hardness transfer is capped at the printed soft/hard ratio (G2), else null. `basis.rpm` is the Suggest RPM and the speeds an apply writes, on every op (also where `shipped_power` is unmodeled): {value, rpm, feed_mm_min, plunge_mm_min, ramp_feed_mm_min, chip_load_mm, flutes, radial_lift, slot_ring_feed_mm_min}; `slot_ring_feed_mm_min` is the feed of the first ring of each level of a contour Pocket (a full slot: the op feed over the lift), null on other ops; `value` is the calculator RPM, and feed_mm_min = chip_load_mm x flutes x rpm x radial_lift before the caps, rounded down. Under constant_chip it adds {chart_rpm, binding, limits: [{limit, label, rpm}], reached_feed_share}: `binding` names the limit that sets the RPM (spindle_max, cutting_ceiling, z_axis_rate, power_at_rpm, operator_ceiling, chart_rpm, vendor_rpm_max), a null limit rpm admits every RPM of the spindle, and `reached_feed_share` is {share, fed_time_s, at_feed_time_s} of the generated toolpath (the part of the fed time at the commanded feed; a report, no cap; null before generation). `basis.plunge` is {source: {headline, detail}, value_mm_min, re_derived}: the plunge claim or named repo rule (G10), the plunge that ships, and {from_mm_min, to_mm_min, binding} when the funnel re-ran the plunge rule at the shipped feed, else null. `basis.entry` is one {headline, detail, caution} per entry rule (ramp angle, helix radius and pitch, the core or centre pip, the clearance, the straight-plunge caution), in card order. `basis.ramp` is {source: {headline, detail}, headline, detail, arm, value_mm_min}; `arm` is \"Sourced/<binding>\" (the G6 chip claim), \"PlungeSlope/<binding>\" (the G10 plunge slope; binding CutFeed, ChipTerm or PlungeTerm) or \"NoEntryFeed\", and null when no record was filed. Read this before set_toolpath_param when you want to know why Suggest chose a value. Does not mutate the project. `limit_rows` (P29-10, `ProjectSession::limit_rows`): the Suggest RPM against each named RPM limit, one row per limit (`subject` `rpm`, `check`: limit, value, bound, unit, side, margin, state, basis, binding; `caveats`, `exemption`, `tone`, `face`, `detail`); it repeats `basis.rpm.limits` in the common row."
    )]
    async fn get_suggest_rationale(
        &self,
        Parameters(IndexParam { index }): Parameters<IndexParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::GetSuggestRationale { index })
                .await,
        )
    }

    #[tool(
        name = "get_safe_envelope",
        description = "Feeds contract K2b: the safe envelope of the toolpath at `index`, the space of safe (depth, width) choices for this tool, machine and material. Returns `axes` (plane, axial_bar, radial_bar or fixed, with the spans), `boundary` (one limit per row: kind, law, basis and edge: an ap ceiling, a slot step, an ap(ae) curve, a floor, per_point, or unmodelled with its reason), `speeds` (the grid: ap, ae, rpm, feed, plunge, chip, power, power_case and power_width_mm (the pre-sim case the power is the worst of, and the width it is evaluated at: ae, the planner cap min(trochoid_cap_mult x ae, D), or the slot D), available power, fits_power, rubbing, feed_capped; capped: `points_total_matching`, `points_returned`, `points_truncated`), `proposal` (the point Apply all writes, with its basis), `proposal_binding` (the limit that lowered it), `binding_cut` (P29-7: the declared cut that sets that limit at the proposal, for example \"slot ring\" or \"planner cap\"; each `boundary` row has its own `binding_cut`), `limit_rows` (P29-10: one row per record: `subject` (`planned` with the declared `cut`, `occurs` and `at`, its point on the width x depth plane {ae_mm, ap_mm, own_depth} (own_depth true: an entry at its own depth); or `stated_cut` (P29-10 10i: a declared cut at the operator's stated point, the same fields as `planned`, judged by the same driver at the stated depth, width and stored feed), or `stated`, the operator's point against one limit that is not a limit of each cut), `check` (limit, value, bound, unit, side, margin, state, basis, binding, population), `compared` (`load`, `depth` or `width`: what the value and the bound are; a depth row's face names the depth and the limit as the cause of the cap), `caveats` (before_modulation (P29-10z, P30-2: a chip-maximum row of a cut that the simulation's feed modulation re-timed and capped at this bound, on an op that holds a CURRENT modulated result; the row reads the stated feed, the tone is advisory; review F5 (c): a stated row only, a proposal row keeps until_modulated since an apply drops the modulation), until_modulated with its `export` (P30-2: the same row on an op with no current modulated result; `export` `stated` or `older_modulation` names what an export carries now; the tone keeps its gating value, and an export of an op with no current simulation warns `export.stated_cut_over_limit` for its worst stated row of any limit with the gating tone; review R8: after a fresh simulation it warns only for a stated row of a limit with no sample gate: the vendor depth table, the rubbing floor and the plunge rate; operator ruling 2026-11-15: the rubbing floor of an entry cut is red in the Limits drawer and never writes this warning), worst_case (review F2: only on an entry row whose value reads its own depth: a depth ceiling or the power), lower_bound (review F3: it does not soften an exceeding row), stored_feed (only where the rounding of the stored feed decides the state), advisory_floor with its `why` (P29-10 PB: a chip-minimum row whose vendor row prints one value, is extrapolated or prints no width window: the floor is a reference, the tone is advisory), may_occur with its row, advisory, no_samples, at_earlier_leave), `exemption` (the EXEMPTIONS row), `tone` (within, exceeds, exceeds_advisory, no_number, not_applicable), `face` (one line, at most 60 characters) and `detail` (every clause); the planned rows hold one row per declared cut and limit at the proposal: the force budget, the deflection and the vendor depth table against the proposal depth or an entry's own depth, the chip band and the rubbing floor against the planned peak chip, the vertical rate `plunge_rate` (mm/min) against the one vertical-rate limit at the stated speed), `notes` (P29-10: `[{kind, face, text}]`, kind `no_depth`, `move_budget_not_met`, `computed_width`, `force_budget_floor` or `move_budget_conflict`; a cut that the plan may not cut is no note, its rows carry the `may_occur` caveat), `plane_marks` (P29-10 10g: {proposal, stated}: each declared cut at a point of the plane, at the proposal (the point of the planned rows) and at the stated point, with `describes_rows`), `force_budget_columns` (the force-budget edge column by column: `ae_mm`, `ap_mm`, `sets` (force_budget, depth_floor or flute_top: a geometric cap) and the `cut` whose ceiling is the lowest there), `outside_cut` (the declared cut that places the stated point outside, or null), `stated` (the operator's point) and `operator` (inside, or outside with the binding limit; P29-10 10i: no margin, the stated row with `check.binding` holds the number). Read it before `apply_feeds` with a pick. Does not mutate the project."
    )]
    async fn get_safe_envelope(
        &self,
        Parameters(IndexParam { index }): Parameters<IndexParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::GetSafeEnvelope { index })
                .await,
        )
    }

    #[tool(
        name = "get_toolpath_lineage",
        description = "Feeds contract K8: the lineage of the generated toolpath at `index`: which facts the toolpath used and how each is known. Returns `cut` (the op's CutSpec: radial and axial kind and value, total depth, first pass), `pick` (the envelope pick {ap_mm, ae_mm} when a stored depth or width has the \"picked\" stamp, else null), `speeds` (depth_per_pass, stepover, spindle_rpm, feed_rate, plunge_rate, ramp_feed_rate: each {value, basis {source, reference}}), `tool_facts` (fact, the value planning used, state: stated, catalogue, estimated or unknown; an unknown fact plans at the old loader default), `entry` (the entry contract and the count of the entries made per kind), `findings` (each generation finding id with its consequence: warn_machine, warn_tool, warn_part or info, and a detail; one `tool.fact_unknown` warning per unknown tool fact) `rules` (the K5 rule rows) and `steps` (P13b: one record per step that moved a feeds number: step, quantity (rpm, chip, feed, depth, width, plunge, ramp, power), value_in, factor, value_out, basis; a `stated_by_operator` or `later_write` record ends a chain whose value a later write replaced) and `measured` (K7, with a fresh simulation, else null: case, placed, outside, peak, and `row`: the worst outside sample as one limit row (P29-10, subject `measured_point`: check, compared, caveats, exemption, tone, face, detail), null when no sample is outside). The reply carries `run_state`; a toolpath with no result returns its stored lineage (the project file keeps the step records; no entries, findings or rules). Does not mutate the project."
    )]
    async fn get_toolpath_lineage(
        &self,
        Parameters(IndexParam { index }): Parameters<IndexParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::GetToolpathLineage { index })
                .await,
        )
    }

    #[tool(
        name = "get_cut_trace",
        description = "Get simulation cut trace data: semantic summaries, structural span summaries, hotspots, issues, and (for drill toolpaths) drill_summaries. Run simulation first. Filter to a single toolpath via toolpath_id — that is the project-level ID from list_toolpaths, NOT the index; an id matching no toolpath is refused with the valid ids. Or filter to a structural span via span_kind (e.g. \"depth_pass\"), span_id (from inspect_spans), or pass_index (DepthPass payload, 0-based). Set include_drill_samples=true to also include the per-peck DrillSample stream. capped_move_count and capped_min_feed_mm_min count the moves with a feed cap (a load rule lowered the feed); capped_moves lists them (default 50), omitted when there are none. EVERY array is bounded: span_summaries and semantic_summaries default to 200, drill_samples to 500, and the whole response to 8 MiB. Each array reports <name>_total_matching / _returned / _truncated / _cap, so a shortened array always says so; a section dropped by the byte backstop is omitted, named in sections_not_computed, and sets complete=false — never rendered as an empty array. Narrow with the filters rather than raising the caps."
    )]
    async fn get_cut_trace(
        &self,
        Parameters(CutTraceParam {
            toolpath_id,
            max_hotspots,
            max_issues,
            span_kind,
            span_id,
            pass_index,
            include_drill_samples,
            max_span_summaries,
            max_semantic_summaries,
            max_toolpath_summaries,
            max_drill_summaries,
            max_drill_samples,
            max_capped_moves,
            max_response_bytes,
        }): Parameters<CutTraceParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::GetCutTrace(
                GetCutTraceArgs {
                    toolpath_id,
                    max_hotspots,
                    max_issues,
                    span_kind: span_kind.map(|k| k.token().to_owned()),
                    span_id,
                    pass_index,
                    include_drill_samples: include_drill_samples.unwrap_or(false),
                    caps: rs_cam_mcp::response::CutTraceCaps::from_params(
                        max_span_summaries,
                        max_semantic_summaries,
                        max_toolpath_summaries,
                        max_drill_summaries,
                        max_drill_samples,
                        max_capped_moves,
                        max_response_bytes,
                    ),
                },
            )))
            .await,
        )
    }

    #[tool(
        name = "get_generation_debug_trace",
        description = "Get the generation-time debug trace for a toolpath: per-pass spans with exit_reason, idle_count, yield_ratio, xy_bbox, plus a diagnostic summary. Primary surface for diagnosing adaptive3d slice planning. Run generate_toolpath first. Filter by span_kind, exit_reason, or max_yield_ratio to narrow the response."
    )]
    async fn get_generation_debug_trace(
        &self,
        Parameters(GenDebugTraceParam {
            index,
            span_kind,
            exit_reason,
            max_yield_ratio,
            max_spans,
        }): Parameters<GenDebugTraceParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::GetGenerationDebugTrace {
                index,
                span_kind,
                exit_reason,
                max_yield_ratio,
                max_spans,
            })
            .await,
        )
    }

    #[tool(
        name = "inspect_model",
        description = "Inspect all loaded models: mesh stats, bbox, BREP face summary, polygon summary; for a drawing the import options and report, `open_shapes` (each open path with its key, length and end gap) and `drawing_edits` (the edit ledger of `edit_model_drawing`, each edit with its outcome; a lost edit names its path). Returns a JSON array."
    )]
    async fn inspect_model(&self) -> String {
        self.cheap_read(McpRequestKind::InspectModel, McpReadKind::InspectModel)
            .await
    }

    #[tool(
        name = "inspect_stock",
        description = "Inspect stock configuration: dimensions, origin, material, padding, alignment pins, and the stock changes of every setup with their simulated volumes."
    )]
    async fn inspect_stock(&self) -> String {
        self.cheap_read(McpRequestKind::InspectStock, McpReadKind::InspectStock)
            .await
    }

    #[tool(
        name = "inspect_machine",
        description = "Inspect machine profile: spindle, power, feeds limits, rigidity factors."
    )]
    async fn inspect_machine(&self) -> String {
        self.cheap_read(McpRequestKind::InspectMachine, McpReadKind::InspectMachine)
            .await
    }

    #[tool(
        name = "inspect_brep_faces",
        description = "Inspect BREP faces and edges for a STEP model. Returns detailed surface types, normals, radii, bboxes, and edge dihedral angles."
    )]
    async fn inspect_brep_faces(
        &self,
        Parameters(ModelIdParam { model_id }): Parameters<ModelIdParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::InspectBrepFaces { model_id })
                .await,
        )
    }

    #[tool(
        name = "list_model_items",
        description = "Geometry selection: list the items of one model (a closed loop, an open path, a point, a circle, a flat STEP face), in import order, each with its kind, layer, measure and match `key`. A STEP or STL model also gives its part outline (one closed loop at the model bottom Z, `role: \"part_outline\"`, last; other rows give `role: null`): the default Profile (side Outside) cuts it to the model bottom, and an area op refuses it. Filter by `layer` and `kind`. An STL has no BREP faces: `kind: \"face\"` lists its flat regions (computed on the first ask, in Z order) and is the only call that lists them. `near: {\"xy\": [x, y], \"radius_mm\": r}` (model frame) lists only the items whose lines pass within `r` of the point, nearest first: the same rule as a viewport click. To pick an item, copy its `key` into `edit_toolpath_selection` `{\"add_pick\": <key>}`. The key names the model as `{\"model\": id}`; on a toolpath of that model the pick is stored as `\"toolpath_model\"`, so a viewport click on the same item toggles the same pick."
    )]
    async fn list_model_items(&self, Parameters(param): Parameters<ListModelItemsParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::ListModelItems(param))
                .await,
        )
    }

    #[tool(
        name = "selection_status",
        description = "Geometry selection: what a selection of the toolpath at `index` resolves to, with no generation. `target` is `\"op\"` (default: the selection of the op) or `\"boundary\"` (the selection of a `Selection` machining boundary; a 3D op holds its face picks there). The answer generation gives: `counts` (items cut, by kind), `faces_by_facing` (`{up, down}`: the faces by facing in the setup frame; an op refuses a down face, a boundary keeps it), `islands`, `skipped_by_kind` (items the default rule matched that the op cannot cut), `notes` (the skipped open paths; under the floor `each_face`, a face whose floor is at or above the top, which the op skips: it refuses only when every face is at the top), `lost` (picks that name no item or more than one), `refusal` (the refusal text, or null), `holes` (a drill op: the holes it drills, in the model frame), `selected` (the key of every selected item), `item_states` (one `{key, state, floor_z, hole_fit}` per item of the toolpath model, in import order; `state` is `cut`, `island`, `skipped`, `excluded` or `not_selected`; `floor_z` is the floor Z of a cut face under the floor `each_face`, setup frame, else null; `hole_fit` is the fit of a point or circle of a Drill or Bore against the tool: `no_size`, `tool_size`, `larger`, `leaves_core` or `smaller`, else null; a Drill cuts `tool_size` and points, a Bore cuts `larger`, and `add_bore_from_drill` adds a Bore for the `larger` circles of a Drill), `extended` (a Pocket with `open_paths` `extend_left` or `extend_right`: the outer ring of each area beside an open path out to the stock; a Pocket with `cut_past_open_sides` true: the outer ring of each face area that grew past its open sides to the stock; `[[x, y], ...]` in the model frame) and `foreign` (`{key, state, floor_z}` for each selected item of another model or of the stock), `faces_not_ready` (the STL model ids whose flat faces are not computed yet: no counts and no refusal until they are; `list_model_items` with `kind: \"face\"` or a generation computes them). The GUI reads the same report and colours the viewport by these states."
    )]
    async fn selection_status(
        &self,
        Parameters(SelectionStatusParam { index, target }): Parameters<SelectionStatusParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::SelectionStatus {
                index,
                target: target.into(),
            })
            .await,
        )
    }

    #[tool(
        name = "list_rule_offers",
        description = "Geometry selection (E5, GT-3): the \"Rule…\" offers of ONE picked item in a selection of the toolpath at `index`, the menu the GUI shows on a right-click in pick mode. `target` is `\"op\"` (default) or `\"boundary\"`; `key` is the item key (copy it from `list_model_items` or `selection_status`). Each offer reads one fact of that item: a circle gives the circles of its diameter and every circle; an up face gives the up faces at its plane Z, every face gives every up face of the model, and a down face on a boundary gives the down faces at its plane Z; a STEP ring, edge or point gives the items of its kind at its Z; a drawing item gives the items of its kind on its layer and every item of its kind. Returns `{index, target, offers: [{label, rule, count, edit}]}`: `count` is the number of items the rule matches, `edit` is the ONE edit the offer writes (the `edit_toolpath_selection` JSON: send it back unchanged as `edit`), or null when a rule of the selection already holds every match. Read only."
    )]
    async fn list_rule_offers(
        &self,
        Parameters(ListRuleOffersParam { index, target, key }): Parameters<ListRuleOffersParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::RuleOffers {
                index,
                target: target.into(),
                key: key.into(),
            })
            .await,
        )
    }

    #[tool(
        name = "tab_layout",
        description = "Geometry selection P4.6: the holding tabs that generation cuts for the Profile at `index`, with no generation. `marks` has one entry per tab, loop by loop and in cut order: `at` (the centre of the lift on the cut ring, drawing frame: the frame of the item keys and of `tab_points`), `on_loop` (the centre on the outline loop, drawing frame: the value a hand tab stores in `tab_points`), `loop_key` (the match key of the loop) and `source` (`\"auto\"`, or `{\"hand\": i}` with `i` the index in `tab_points`). `loops` lists the key of every loop the Profile cuts. Hand tabs replace the automatic tabs of their loop. To edit, write the whole list with `set_toolpath_param` `tab_points` (copy `on_loop` of each tab of a loop to keep them). The read refuses as generation refuses (a far hand tab names its point)."
    )]
    async fn tab_layout(
        &self,
        Parameters(TabLayoutParam { index }): Parameters<TabLayoutParam>,
    ) -> String {
        Self::format_result(self.send_request(McpRequestKind::TabLayout { index }).await)
    }

    #[tool(
        name = "edit_toolpath_selection",
        description = "Geometry selection: apply one edit to a selection of the toolpath at `index`. `target` is `\"op\"` (default: the selection of a 2.5D op; a 3D op holds none and refuses) or `\"boundary\"` (the selection of the machining boundary; it refuses when the boundary source is not `Selection` — set it with `set_boundary_config` first; a face pick there also sets the auto top of an op with no selection). `edit` is exactly one of: `{\"add_pick\": <key>}` (a key from `list_model_items`), `{\"remove_pick\": <key>}` (the item leaves the selection: a rule that holds it turns into picks of all its members less that item), `{\"add_picks\": [<key>, ...]}` and `{\"remove_picks\": [<key>, ...]}` (one edit, one undo step; a key that names no item refuses the whole edit and writes nothing; an `add_pick` key that names no item refuses `PickNamesNoItem` too), `{\"add_rule\": {\"source\": \"toolpath_model\", \"filter\": {\"layers\": [\"CUT\"]}}}`, `{\"remove_rule\": <index>}`, `{\"replace\": {\"rules\": [...], \"picks\": [...], \"excludes\": [...]}}` or `\"reset\"` (the default of the op: nothing, except Face, whose default is the stock outline; for the boundary, the closed shapes of the first drawing model, else nothing). The JSON is the project-file JSON. A new op starts with nothing selected (Face: the stock outline) and refuses until you add picks or a rule; the rule \"every item the op can cut\" is `{\"add_rule\": {\"source\": \"toolpath_model\", \"filter\": {}}}`. While a selection is still a default that holds a rule (Face, a boundary), `add_pick` and `add_rule` REPLACE that default, so the op cuts only what you name; other edits add or remove; `reset` brings the default back. A face pick on a Pocket, Profile, Zigzag, Adaptive 2D or Bore whose floor is still the op default also sets the floor to `each_face`, depth 0, when a picked face lies below the stock top (the reply says so); a face at the stock top keeps the default floor. The edit stales the toolpath; read `selection_status` to see what it cuts."
    )]
    async fn edit_toolpath_selection(
        &self,
        Parameters(param): Parameters<EditToolpathSelectionParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::EditToolpathSelection(
                param,
            )))
            .await,
        )
    }

    #[tool(
        name = "inspect_collisions",
        description = "List collisions detected in the last simulation, grouped by toolpath. Returns holder/shank collisions and rapid collisions with global+local move indices, so the user can drill from the project-wide rapid_collision_count down to the specific toolpath and lift/retract that's clipping uncleared stock. Run run_simulation first."
    )]
    async fn inspect_collisions(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::InspectCollisions(NoArgs)))
                .await,
        )
    }

    #[tool(
        name = "inspect_spans",
        description = "Inspect the structural spans (Operation, DepthPass, Region, Entry, LeadOut, LinkBridge, DressupArtifact, GeometryRefit, RapidOrderBarrier) of a generated toolpath. With no filter, returns a summary: total `kind_counts` plus outermost spans (Operation + DepthPass) under `top_level` with child counts. Pass `kind`, `parent_id`, `pass_index`, or `region_id` to retrieve detail spans under `spans`. `kind` is a SpanKind name in snake_case. `parent_id` is a span id from a previous call (drill: Operation → DepthPass → Region). `pass_index` matches DepthPass payload; `region_id` matches Region payload. `max_spans` caps the result. `area_regions` lists the regions that a 3D Adaptive with By Area ordering detected (order = the Region span's region_id, cell_count, bbox_xy, surface and level Z ranges); it is null for every other toolpath and for Global ordering. Both arrays report their own bound in one vocabulary: the summary's `top_level_total_matching` / `_returned` / `_truncated` / `_cap`, and the detail's `spans_total_matching` / `_returned` / `_truncated` / `_cap`. A shortened array always says so. Run generate_toolpath first."
    )]
    async fn inspect_spans(
        &self,
        Parameters(InspectSpansParam {
            index,
            kind,
            parent_id,
            pass_index,
            region_id,
            max_spans,
        }): Parameters<InspectSpansParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::InspectSpans {
                index,
                kind: kind.map(|k| k.token().to_owned()),
                parent_id,
                pass_index,
                region_id,
                max_spans,
            })
            .await,
        )
    }

    // ── Mutation tools ───────────────────────────────────────────────

    #[tool(
        name = "add_alignment_pin",
        description = "Add one alignment pin to the stock pins, stock-local mm (X0 Y0 at the stock's min corner). A thin form of set_alignment_pins: a pin within 0.01 mm of a stored pin is skipped. The reply gives stale_toolpaths (only the pin-drill toolpath and what depends on it go stale), pin_drill (a list, one row for each pin diameter: diameter_mm and what happened to the pin-drill toolpath of that size: created in the first Top setup at 0 deg (refused when none exists or no tool of that diameter exists; the reason says so), updated, removed, unchanged) and pin_report (seats, keyed, margin, bar, the closest wrong seating turn, the setup it judged)."
    )]
    async fn add_alignment_pin(
        &self,
        Parameters(param): Parameters<AddAlignmentPinParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddAlignmentPin(param)))
                .await,
        )
    }

    #[tool(
        name = "remove_alignment_pin",
        description = "Remove one alignment pin by index (0-based). A thin form of set_alignment_pins, with the same reply: stale_toolpaths, pin_drill and pin_report."
    )]
    async fn remove_alignment_pin(
        &self,
        Parameters(param): Parameters<RemoveAlignmentPinParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::RemoveAlignmentPin(param)))
                .await,
        )
    }

    #[tool(
        name = "set_alignment_pins",
        description = "Replace the whole alignment pin set in one step (one undo entry, one stale set). pins: [{x, y, diameter}] in stock-local mm (X0 Y0 at the stock's min corner); an empty list removes every pin and every pin-drill toolpath. Only the pin-drill toolpaths and what depends on them go stale. There is one pin-drill toolpath for each pin diameter, and it drills the pins of that diameter with a tool of that diameter: it is created in the first Top setup at 0 deg (refused when no such setup exists, or when no tool of that diameter exists: add one with add_tool, then set the pins again), its holes move, or it is removed when no pin has its diameter. The reply gives stale_toolpaths, pin_drill (one row for each diameter: diameter_mm, action, reason) and pin_report (seats, seat_mismatch_mm, keyed, keying_margin_mm, keying_bar_mm, wrong_seating, wall_to_stock_edge_mm, wall_to_part_mm, wall_to_keep_out_mm, walls per pin, part_models, pin_tools (one row for each pin diameter: the pin-drill toolpath, the tool, the tool candidates of that diameter, the blocker), preset, the judged setup)."
    )]
    async fn set_alignment_pins(
        &self,
        Parameters(param): Parameters<SetAlignmentPinsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetAlignmentPins(
                PinSetRequest::Replace(param),
            )))
            .await,
        )
    }

    #[tool(
        name = "place_alignment_pattern",
        description = "Replace the alignment pin set with a keyed preset, dimensioned along the flip axis of the first setup that turns the part over in plane (Bottom at 0 or 180 deg, or 90/270 on a square stock). along = distance along the axis from its first end; across = distance from the axis. Bottom at 0 deg: the axis is y = D/2 from x = 0, so along is X. Bottom turned 180 deg: the axis is x = W/2 from y = 0, so along is Y. preset 'axis_plus_mirror_pair' takes axis_along, pair_along, pair_across (> 0) and diameter: one pin on the axis plus a mirror pair. preset 'two_mixed_diameters' takes small_along, large_along, small_diameter and large_diameter (> small): two pins on the axis. Refuses when no setup flips the part in plane, or when a parameter of the preset is missing. Same reply as set_alignment_pins."
    )]
    async fn place_alignment_pattern(
        &self,
        Parameters(param): Parameters<PlaceAlignmentPatternParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetAlignmentPins(
                PinSetRequest::Pattern(param),
            )))
            .await,
        )
    }

    #[tool(
        name = "move_alignment_pins",
        description = "Move every alignment pin by (dx, dy) mm as one set; the diameters do not change. Refuses when the stock has no pins. Same reply as set_alignment_pins."
    )]
    async fn move_alignment_pins(
        &self,
        Parameters(param): Parameters<MoveAlignmentPinsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetAlignmentPins(
                PinSetRequest::Move(param),
            )))
            .await,
        )
    }

    #[tool(
        name = "add_stock_change",
        description = "Add a stock change to the end of a setup's list (S4). A stock change adds material to the stock or removes material from it before the setup's first toolpath; the simulation applies the list in order. kind: model (one closed mesh model), outline_fill (fill every space open to the setup's +Z inside the closed 2D outlines, up to level_z; it fills what earlier toolpaths cut) or outline_extrude (a prism from z_bottom to z_top). Every Z is in the SETUP frame (the frame the setup's toolpaths use). A remove cannot use outline_fill. The material is a catalogue name (default: the stock material) or custom_material. Refusals name the rule. Returns the new change id."
    )]
    async fn add_stock_change(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::AddStockChangeParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddStockChange(param)))
                .await,
        )
    }

    #[tool(
        name = "edit_stock_change",
        description = "Edit one stock change of a setup in place (S4). Each given field replaces that part; the others stay. enabled turns the change on or off. Give kind with its model_ids and Z values to change the geometry; without kind, model_ids and the Z values patch the current geometry. Every Z is in the setup frame. An edit that changes what the change does drops the simulation and the rest results from this setup on; a rename drops nothing."
    )]
    async fn edit_stock_change(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::EditStockChangeParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::EditStockChange(param)))
                .await,
        )
    }

    #[tool(
        name = "move_stock_change",
        description = "Move one stock change of a setup to a new 0-based position in its list (S4). The setup applies its stock changes in list order."
    )]
    async fn move_stock_change(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::MoveStockChangeParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::MoveStockChange(param)))
                .await,
        )
    }

    #[tool(
        name = "remove_stock_change",
        description = "Remove one stock change from a setup by its id (S4)."
    )]
    async fn remove_stock_change(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::RemoveStockChangeParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::RemoveStockChange(param)))
                .await,
        )
    }

    #[tool(
        name = "add_obstacle",
        description = "Add an obstacle to the end of a setup's list (K1). An obstacle is a fixture or a keep-out zone (one concept): every operation of the setup keeps the tool (cutter, shank and holder) out of it, grown by its clearance; the tool crosses it at the obstacle plane (its top + clearance + 5 mm); the simulation counts a hit as a collision. kind: box (min and max [x, y, z]), outline_extrude (closed 2D outlines of model_ids, from z_bottom to z_top) or model (one mesh model). Every value is in the SETUP frame (the frame the setup's toolpaths use). clearance default 3 mm. Adding an enabled obstacle drops the setup's results. Returns the new obstacle id."
    )]
    async fn add_obstacle(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::AddObstacleParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddObstacle(param)))
                .await,
        )
    }

    #[tool(
        name = "edit_obstacle",
        description = "Edit one obstacle of a setup in place (K1). Each given field replaces that part; the others stay. enabled turns it on or off. Give kind with its values to change the geometry kind; without kind, min, max, model_ids, z_bottom and z_top patch the current geometry. Every value is in the setup frame. An edit that moves the obstacle drops the setup's results and their dependents; a rename drops nothing."
    )]
    async fn edit_obstacle(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::EditObstacleParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::EditObstacle(param)))
                .await,
        )
    }

    #[tool(
        name = "remove_obstacle",
        description = "Remove one obstacle from a setup by its id (K1)."
    )]
    async fn remove_obstacle(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::RemoveObstacleParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::RemoveObstacle(param)))
                .await,
        )
    }

    #[tool(
        name = "add_setup",
        description = "Add a new setup (workholding orientation) to the project. Returns the new setup index and ID. Use set_setup_face to change orientation."
    )]
    async fn add_setup(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::AddSetupParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddSetup(param)))
                .await,
        )
    }

    #[tool(
        name = "set_setup_face",
        description = "Set the face-up orientation for a setup. Options: 'top' (default), 'bottom', 'front', 'back', 'left', 'right'. Controls which face of the stock is accessible to the spindle."
    )]
    async fn set_setup_face(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::SetSetupFaceParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetSetupFace(param)))
                .await,
        )
    }

    #[tool(
        name = "set_setup_rotation",
        description = "Set a setup's in-plane rotation of the stock about Z: \"0\", \"90\", \"180\" or \"270\" degrees. This is the second half of setup orientation alongside `set_setup_face` — it describes how the physical board is turned on the bed between setups, and it moves the emission frame for every toolpath in the setup. A 90-degree rotation does NOT map a non-square stock onto itself; for a diagonal alignment-pin pair on a rectangular board the in-plane mapping is usually 180. Invalidates the setup's toolpaths — regenerate to apply."
    )]
    async fn set_setup_rotation(
        &self,
        Parameters(param): Parameters<SetSetupRotationParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetSetupRotation(param)))
                .await,
        )
    }

    #[tool(
        name = "move_toolpath_to_setup",
        description = "Move a toolpath from its current setup to a different setup. Both indices are 0-based."
    )]
    async fn move_toolpath_to_setup(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::MoveToolpathToSetupParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::MoveToolpathToSetup(
                param,
            )))
            .await,
        )
    }

    #[tool(
        name = "import_model",
        description = "Import a model file into the current project. Supported formats: .stl (3D mesh), .dxf (2D vectors), .svg (2D vectors), .step/.stp (BREP CAD). Auto-detects format from file extension. Optional `units` (the scale; the project-file JSON, e.g. {\"kind\": \"inches\"}) and `join_tolerance_mm` (DXF and SVG: open piece ends closer than this join; default 0.01). Returns model ID, geometry summary, and for a drawing `import_report` (the join per layer)."
    )]
    async fn import_model(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::ImportModelParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::ImportModel(param)))
                .await,
        )
    }

    #[tool(
        name = "set_model_import_options",
        description = "Set the import options of a drawing model (DXF or SVG): `units` (the scale) and `join_tolerance_mm`. The model reads its file again with them, as the GUI model panel does. A changed join can change the items: picks of the old pieces flag as lost, and the toolpaths that read the model go stale. Returns the new `import_options`, `import_report` and bbox."
    )]
    async fn set_model_import_options(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::SetModelImportOptionsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetModelImportOptions(
                param,
            )))
            .await,
        )
    }

    #[tool(
        name = "edit_model_drawing",
        description = "Join and close the open paths of a drawing model (DXF or SVG), as the GUI model panel does. The model keeps each act in its edit ledger (saved in the project file) and does it again after every reload, rescale and relink. `edit` is exactly one of: `{\"add\": <edit>}`, `{\"remove\": <index>}` or `{\"replace\": [<edit>, ...]}`. An <edit> is `{\"join_within\": {\"tolerance_mm\": 0.5}}` (optional `\"layer\"`; a join never crosses a layer), `{\"close_with_line\": {\"path\": <key>}}`, `{\"move_ends_together\": {\"path\": <key>}}` or `{\"join_two\": {\"a\": <key>, \"b\": <key>}}`, with path keys from `inspect_model` `open_shapes`. An `add` edit is in model mm, as `open_shapes` gives it; the ledger stores it in the file units of the join tolerance (before the declared units), so a rescale keeps it. A `replace` list is in those file units: the `edit` values that `inspect_model` `drawing_edits` gives. An `add` that does not apply now (a lost key, a join across layers) is refused. The edit stales the toolpaths that read the model. Returns `open_shapes` and `drawing_edits` (each edit with its outcome; a lost edit names its path)."
    )]
    async fn edit_model_drawing(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::EditModelDrawingParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::EditModelDrawing(param)))
                .await,
        )
    }

    #[tool(
        name = "load_project",
        description = "Load a project TOML file. Must be called before other tools if no project was specified on startup. Loading REPLACES the project currently open: when that project has unsaved changes the load is refused, naming what would be lost — save it first with save_project, or pass discard_unsaved: true."
    )]
    async fn load_project(
        &self,
        Parameters(LoadProjectParam {
            path,
            discard_unsaved,
        }): Parameters<LoadProjectParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::LoadProject {
                path,
                discard_unsaved,
            })
            .await,
        )
    }

    #[tool(
        name = "save_project",
        description = "Save the current project state to a TOML file."
    )]
    async fn save_project(&self, Parameters(param): Parameters<SaveProjectParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SaveProject(param)))
                .await,
        )
    }

    #[tool(
        name = "export_gcode",
        description = "Export G-code to a file path. No finding refuses the export (K6): the reply and the program header name each warning (danger, id, toolpath, face): height planes out of order, a cut into the model, a non-centre-cutting plunge or descent, a tool-load exceedance or an unmodelled load row, and an ENABLED operation left out because it has no current result (not generated, still generating, waiting on upstream stock, failed, or edited since it was generated). Only an emit error (inch units, a feed that is not above zero, controller compensation on a post without it) stops the file. A disabled toolpath is skipped. P30-1: the reply ends with \"Feeds that run:\", one line per emitted toolpath from its feed record (`ProjectSession::emitted_feeds`): the smallest and largest emitted cutting feed, the count of cutting moves above the stated feed and the feed stage, then an entry line where the largest plunge or ramp feed is not the stated one; the program header holds the same record under each op label. Operator rulings 2026-11-15: an op whose emitted feeds hold a cutting move above the stated feed, or an entry above its stated plunge or ramp feed, carries the warning export.feed_above_stated (from feed optimisation, or after a simulation with feed modulation in the full mode; cap_only, the default, raises no feed); the detail names the largest feed, the stated feed, the count of moves above it and what set the feeds. P32: an op whose modulation held moves at the rubbing floor, above a load cap (spindle power, tool deflection), carries the warning export.feed_held_at_floor with the count of those moves per limit; the same text is a line of the op in \"Feeds that run:\". Run book (2026-11-23): beside each file it writes, the export writes the run book `<stem>.runbook.html` (setups, zero, tool cards, op times, simulation images; core `export::runbook`) and one program per tool segment in `<stem>_by_tool/`; the reply names the page, or why it was not written."
    )]
    async fn export_gcode(&self, Parameters(param): Parameters<ExportParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::ExportGcode(Box::new(param)))
                .await,
        )
    }

    #[tool(
        name = "get_tool_load_report",
        description = "Per-toolpath tool-load report: chipload, power, deflection verdicts. Each criterion is independent (no scalar load %). Each gate uses a typed verdict: ChiploadVerdict (Within carries approach-to-min/max metrics, Exceeds carries ChipSide + ChiploadStatistic + ChipBounds), PowerVerdict (carries peak_kw + available_kw on both arms), DeflectionVerdict (carries peak_mm + DeflectionBounds with 50µm/200µm thresholds). All three states are Within/Exceeds/Unmodeled. `limit_rows` (P29-10, `ProjectSession::limit_rows`): one entry per toolpath, `{toolpath_id, toolpath_name, rows}` (a toolpath with no verdict, a disabled op, gets its no-simulation rows): one row per gate and cut group (`subject` `group` with `group`, `headline`, `samples`, `material`; the not-judged and no-sample cells included), the gantry-push row, one row per drill gate and per own material; each row holds `check` (limit, value, bound, unit, side, margin, state, basis, binding, population), `caveats`, `exemption`, `tone`, `face` and `detail`; it repeats `load_report` in the common row. `load_report.per_toolpath[]` has no `groups` key (P29-10 10e): every gate cell is a `limit_rows` row. `emitted_feeds` (P30-1): one entry per toolpath with a result, `{toolpath_id, name, line, warning, feeds}`; `warning` (operator ruling 2026-11-15) is the text of the export warning export.feed_above_stated of the toolpath, or null when no move runs above a stated feed; `feeds` is the record of the feeds that an export emits now (`ProjectSession::emitted_feeds`, the record of the G-code header): `stage` (`{kind: planned | modulated_current | modulated_superseded, simulation_run, current_run}`), `feed_optimised`, `stated_mm_min`, `cutting` (`min_mm_min`, `max_mm_min`, `moves`, `above_stated`: fed moves of the body cut kinds, compared as F words), `plunge` and `ramp` (`max_mm_min`, `stated_mm_min`), and P32: `modulation_mode` (`cap_only`, `full`, or null for planned feeds) and `held` (`moves`, `power`, `deflection`, `force_budget`: the moves that the modulation held at the rubbing floor, above a load cap); `line` is the text of the GUI and the CLI."
    )]
    async fn get_tool_load_report(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::GetToolLoadReport(NoArgs)))
                .await,
        )
    }

    #[tool(
        name = "get_toolpath_diagnostics",
        description = "Unified per-toolpath diagnostic list. Returns a Vec<Diagnostic> with severity (info/hint/caution/critical/blocking), category (safety/geometry/tool_load/quality/efficiency/state), confidence (verified/approximate/static/heuristic), state (current/needs_simulation/stale_evidence/not_applicable), source, message, optional evidence (sample range, LUT row, geometric compare), optional fix payload, and supersedes graph. Heuristic pre-sim hints are auto-suppressed when verified sim evidence is current. This is the recommended view — it merges tool-load gates, drill gates, feeds-calculator warnings, stale-default defects, and static config checks into one canonical list."
    )]
    async fn get_toolpath_diagnostics(
        &self,
        Parameters(IndexParam { index }): Parameters<IndexParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::GetToolpathDiagnostics { index })
                .await,
        )
    }

    #[tool(
        name = "get_project_diagnostics",
        description = "Project-wide diagnostics (rapid collisions, holder collisions, plunge stress, high air-cut percentage, generated-empty). Returns a Vec<Diagnostic> in the same unified schema as get_toolpath_diagnostics. Pair with get_toolpath_diagnostics for per-toolpath findings. The air-cut finding needs a cut trace: without one (no simulation, or a result that holds no trace) no air-cut diagnostic appears, and that absence is NOT MEASURED, not clean. Read `cut_metrics_not_measured` from get_diagnostics for the reason."
    )]
    async fn get_project_diagnostics(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::GetProjectDiagnostics)
                .await,
        )
    }

    #[tool(
        name = "set_toolpath_param",
        description = "Set a toolpath parameter. Common params: feed_rate, plunge_rate, stepover, depth_per_pass. Config-specific params vary by operation type — call `get_operation_schema` for the full typed list. `value` accepts ANY JSON type: numbers, strings (enum-valued params), booleans, and ARRAYS/OBJECTS for list-valued params — e.g. a drill op's hole list `[[2.5, 2.5], [237.5, 247.5]]`. Geometry selection P6: Profile `side` takes `\"on\"` (the tool centre on the line); Pocket `open_paths` takes `\"skip\"`, `\"extend_left\"` or `\"extend_right\"` (extend each open path to the stock, on that side of the drawn direction). Pocket `cut_past_open_sides` takes `true` or `false` (default false): on a model face or ring, clear the stock beyond the edges of the face that have no wall, out to the stock edge. Waterline `helical` takes `true` (default: each stack of matching rings cuts with one entry) or `false` (one entry per ring and level); the old name `continuous` is accepted as an alias for one release. Waterline `climb` (and Unified Finish `waterline_climb`) takes `true` (default: each ring runs with the material on its right, a climb cut with a clockwise spindle) or `false` (the ring runs the other way, a conventional cut, from the same start point). Pass the array itself, not a string containing one; a stringified container is unwrapped server-side as a fallback. Writes the raw value with no validation and no clamps — use `apply_feeds` when you want the engine's guarantees. A raw write does no lock arithmetic: the GUI Passes tab lock (`feeds_lock` in `get_toolpath_params`) moves a dependent feed or spindle speed, and this tool writes the one param it names. This writes the OPERATION's own params only: it cannot change which cutter or which input model the toolpath is bound to, and refuses those keys — use `set_toolpath_tool` / `set_toolpath_model`. Marks the toolpath as stale — regenerate to apply."
    )]
    async fn set_toolpath_param(
        &self,
        Parameters(param): Parameters<SetToolpathParamInput>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetToolpathParam(param)))
                .await,
        )
    }

    #[tool(
        name = "add_toolpath_via_gui",
        description = "Add a toolpath the way the GUI's Add menu does, through the same handler the menu item reaches. It binds the FIRST tool in project order that the operation accepts (the add-time Suggest door is the acceptance rule). When no project tool fits, the op is STILL made, with no tool (Scallop in a project whose only tool is a flat end mill is the standing example): `created.no_tool` names the state (\"No tool fits: needs a ball nose or a tapered ball nose\"), the op refuses to generate until a tool is set (`set_toolpath_tool`); no toast repeats that state (the inspector Tool row and `list_toolpaths` `run_state` show it). An op that needs a model in a project with no model refuses and creates nothing. The model comes from the core rule: the models of the setup, the selected model (`model_id`, or the model selected in the GUI) when it serves the op, else the first setup model that is native to the op (a drawing for a 2D op, a mesh for a 3D op). The new op starts with no picked faces; `edit_toolpath_selection` sets them. `add_toolpath` takes an explicit tool_index and model_id. On success `created` carries the new index, id, name, the tool (null for no tool) and model it bound, and `no_tool`; on a refusal `created` is null and `refusal` carries the operator-visible text verbatim. `notifications` lists the toasts this call pushed — the same entries `get_notifications` returns. `setup_index` selects that setup first, as clicking it would; omit it to add into the current selection."
    )]
    async fn add_toolpath_via_gui(
        &self,
        Parameters(AddToolpathViaGuiParam {
            operation_type,
            setup_index,
            model_id,
        }): Parameters<AddToolpathViaGuiParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::AddToolpathViaGui {
                operation_type: operation_type.into(),
                setup_index,
                model_id,
            })
            .await,
        )
    }

    #[tool(
        name = "get_notifications",
        description = "Read the GUI's toast stack — what the operator saw — newest first. READ-ONLY: it removes nothing, so two calls return the same entries and a test cannot consume the evidence out from under the next reader. Each entry carries `message`, `severity` (info / warning / error), `age_seconds` since it was pushed, its `ttl_seconds` (set by severity in File ▸ Preferences ▸ General when the toast was pushed; read it from each entry) and `visible` (still inside its TTL). The stack lives only in the running GUI process: it is not persisted, ages are measured from the push, and it is empty after a restart. Entries are dropped once expired, by a collector that runs on the frame loop — `include_expired` (default true) keeps ones that have aged out but not yet been collected, which is what you want when asserting a toast that has been on screen for a while. Pair with `add_toolpath_via_gui`, whose refusal is reported only as a toast."
    )]
    async fn get_notifications(
        &self,
        Parameters(GetNotificationsParam {
            include_expired,
            limit,
        }): Parameters<GetNotificationsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::GetNotifications(
                GetNotificationsArgs {
                    include_expired: include_expired.unwrap_or(true),
                    limit,
                },
            )))
            .await,
        )
    }

    #[tool(
        name = "set_toolpath_tool",
        description = "Rebind a toolpath to a DIFFERENT CUTTER. This is the only route to a toolpath's tool — `set_toolpath_param` writes the operation's own parameters and refuses the key `tool_id` (no operation declares one); Pencil's `reference_tool_id` is a different thing, the rest reference tool. `tool_id` is the project-assigned `id` from a `list_tools` row, NOT its 0-based position (`add_toolpath` takes a `tool_index` — these differ once a tool has been removed), so check the `tool` object in the reply. Use this to repair an operation blocked on its tool shape: the rebind is ALLOWED even when the operation rejects that shape (e.g. a flat end mill on Scallop), and the generator still refuses until you bind a tool it accepts. Invalidates this toolpath's result and every downstream operation that machines the stock it leaves — regenerate to apply."
    )]
    async fn set_toolpath_tool(
        &self,
        Parameters(param): Parameters<SetToolpathToolParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetToolpathTool(param)))
                .await,
        )
    }

    #[tool(
        name = "set_toolpath_model",
        description = "Rebind a toolpath to a DIFFERENT INPUT MODEL (its geometry input). This is the only route to a toolpath's model — `set_toolpath_param` refuses the key `model_id`. `model_id` is the project-assigned `id` from an `inspect_model` row, NOT a 0-based positional index; the same convention `add_toolpath` uses. A model id that resolves to nothing is refused and the reply lists the ids that exist, so this is also the repair for a toolpath whose stored model reference is missing. The geometry KIND is not checked here (a 2D-only operation can be pointed at a mesh); the operation's own precondition still applies at generate time. A pick of the face selection or the boundary selection that names no item on the new model is dropped (a BREP face id belongs to the model that was bound when it was picked); the reply states the count, and a selection that loses every pick returns to its default. A pick that names an item on the new model stays. Invalidates this toolpath's result and every downstream operation that machines the stock it leaves — regenerate to apply."
    )]
    async fn set_toolpath_model(
        &self,
        Parameters(param): Parameters<SetToolpathModelParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetToolpathModel(param)))
                .await,
        )
    }

    #[tool(
        name = "set_tool_param",
        description = "Set one tool parameter. The COMPLETE accepted `param` set (an enum in the schema; anything else is refused) is: diameter, cutting_length, helix_deg (degrees), corner_radius_mm (end-mill corner, mm), corner_radius (bull-nose corner, mm), included_angle (V-bit full included angle, degrees), taper_half_angle (tapered ball nose cone HALF angle, degrees), shaft_diameter, shank_diameter, stickout, flute_count (whole number), tool_material ('carbide' or 'hss'), cut_direction ('up_cut', 'down_cut', 'compression' or 'straight'; 'straight' is a straight-flute bit: it also writes helix_deg 0, a later non-zero helix_deg on it is refused, and it reads the straight-bit vendor rows), size_units (the display unit, 'metric' or 'imperial'; it changes no stored length and invalidates nothing), centre_cutting ('yes', an object {centre_core_diameter_mm, blade_protrusion_mm} for a tool that does not cut at its centre, or null for not known), v_tip_diameter (the flat tip of a V-bit in mm, 0 for a sharp point, or null for not known). Lengths are mm. A tool fact written here (cutting_length, taper_half_angle, shank_diameter, stickout, flute_count, centre_cutting, v_tip_diameter) is stated. An op stops until its tool states centre_cutting (and a V-bit its v_tip_diameter). Tool NAME, tool_type and tool_number are not settable here. A value outside the tool's domain is refused and nothing is written. Invalidates all toolpaths using this tool — regenerate to apply."
    )]
    async fn set_tool_param(&self, Parameters(param): Parameters<SetToolParamInput>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetToolParam(param)))
                .await,
        )
    }

    #[tool(
        name = "set_toolpath_heights",
        description = "Set a toolpath's clearance/retract/feed/top/bottom Z planes (the heights config that op-specific params don't expose). Each field is optional — omit to leave a plane unchanged; a value pins it to that absolute Z (in the operation's emission frame). Use this to raise the clearance plane above tall uncut features when rapids collide (e.g. a chamfer on a 2D curve over a tall stock rim). Invalidates the toolpath — regenerate to apply."
    )]
    async fn set_toolpath_heights(
        &self,
        Parameters(param): Parameters<SetToolpathHeightsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetToolpathHeights(param)))
                .await,
        )
    }

    #[tool(
        name = "set_toolpath_floor",
        description = "Set the floor of a Pocket, Profile, Zigzag, Adaptive 2D (geometry selection P3.3) or Bore (P6.6) toolpath; `stock_bottom` with depth 0 gives a through hole on a Bore. The floor names its reference, in the project-file JSON: {\"from\": \"top\", \"depth\": 6.0} (mm below the resolved Top height; the default; depth more than 0), \"stock_top\", \"stock_bottom\" (a positive depth cuts into the spoilboard, a negative one leaves a skin), \"model_top\" or \"model_bottom\" (the lowest Z of the model in the setup; a drawing has no model Z, so it refuses at generation) with a depth, or {\"from\": \"z\", \"z\": -20.0} (an absolute Z in the setup frame). {\"from\": \"each_face\", \"depth\": 0.0} cuts each picked face region to its own plane Z less the depth, from the stock top (or a pinned top); every closed area of the selection must be a face (Pocket, Zigzag, Profile, Adaptive 2D). get_operation_schema gives each reference and its domain (`floor`). These floor ops refuse set_toolpath_param floor and a pinned Heights bottom_z (the GUI edits the floor as the Bottom height row). A floor at or above the resolved top refuses at generation. The reply gives `heights` (top_z, bottom_z, top_from, floor_z, floor_refusal); get_toolpath_params gives the same. Invalidates the toolpath — regenerate to apply."
    )]
    async fn set_toolpath_floor(
        &self,
        Parameters(param): Parameters<SetToolpathFloorParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetToolpathFloor(param)))
                .await,
        )
    }

    #[tool(
        name = "add_toolpath",
        description = "Add a new toolpath with default parameters to a setup. Returns the new toolpath index. A 2.5D op starts with nothing selected and refuses (`precondition.selection_empty`) until `edit_toolpath_selection` adds picks or a rule; Face starts on the stock outline. Supported operation types: face, pocket, profile, adaptive, v_carve, inlay, inlay_plug, zigzag, trace, drill, bore, chamfer, drop_cutter, adaptive3d, waterline, pencil, scallop, unified_finish, steep_shallow, ramp_finish, spiral_finish, radial_finish, horizontal_finish, project_curve, alignment_pin_drill."
    )]
    async fn add_toolpath(&self, Parameters(param): Parameters<AddToolpathParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddToolpath(param)))
                .await,
        )
    }

    #[tool(
        name = "add_bore_from_drill",
        description = "Geometry selection P6.7: add ONE Bore toolpath directly after the Drill at `index`, in the same setup, as the GUI \"Add a Bore for these\" action of a Drill hole row does. The Bore takes a copy of the Drill selection, the Drill model, tool, spindle speed, stock source and coolant, and the floor `{\"from\": \"stock_top\", \"depth\": <drill depth>}` (the Drill depth is below the stock top). The heights, feeds, pitch and finish allowance are the Bore defaults. The Drill skips each circle larger than the tool; the Bore cuts it with a helix (`selection_status` `item_states[].hole_fit`). Refuses a toolpath that is not a Drill. Returns the new toolpath `index` and `id`; the indices after it do not move (the Bore joins the end of the toolpath list and sits after the Drill in the setup order)."
    )]
    async fn add_bore_from_drill(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::AddBoreFromDrillParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddBoreFromDrill(param)))
                .await,
        )
    }

    #[tool(
        name = "add_geodesic_body_and_edges",
        description = "Step 7.8: the GUI add menu's template \"Geodesic body + edges\". It adds TWO 3D Rough toolpaths to `setup_index` in one command: \"Geodesic body\" (clearing_strategy geodesic_adaptive, its rest analysis on) and, after it, \"Geodesic edges\" (clearing_strategy contour_parallel, rest machining from previous ops, machining boundary derived_rest_regions of the body with center containment and offset 0). Each op is drafted as `add_toolpath` drafts it (Suggest, the model rule, the first fitting tool). The edge op takes the body's tool unless `edge_tool_index` states one; a tool larger than the body's is refused with the D53 text and nothing is added. `edges: false` adds the body alone (its rest analysis stays off). Returns `body_index` and `edges_index` (null without the edge op); the edge op is the next index."
    )]
    async fn add_geodesic_body_and_edges(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::AddGeodesicBodyAndEdgesParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddGeodesicBodyAndEdges(
                param,
            )))
            .await,
        )
    }

    #[tool(
        name = "remove_toolpath",
        description = "Remove a toolpath by index. Updates setup indices automatically."
    )]
    async fn remove_toolpath(&self, Parameters(param): Parameters<RemoveToolpathParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::RemoveToolpath(param)))
                .await,
        )
    }

    #[tool(
        name = "add_tool",
        description = "Add a new tool to the project. Types: end_mill, ball_nose, bull_nose, v_bit, tapered_ball_nose. The geometry that DEFINES the tool for its type is REQUIRED, not defaulted — `included_angle` for v_bit (a 20-degree V-bit is 20.0), `taper_half_angle` for tapered_ball_nose (cone HALF angle), `corner_radius` for bull_nose — and the call is refused if it is missing, because guessing one silently creates a different cutter. Optional tool facts (K3): flute_count, cutting_length, shank_diameter, stickout, centre_cutting ('yes', or {\"no\": {centre_core_diameter_mm, blade_protrusion_mm}}). A fact given here is stated; an omitted fact is unknown: planning uses the old loader default and the toolpath lineage warns (`tool.fact_unknown`). Also optional: shaft_diameter (6.35 — the cutting ENVELOPE of a tapered ball), tool_number, size_units ('metric' or 'imperial': the unit the size is SHOWN in; omitted, it is inferred from the name, and every length stays mm). Every value NOT supplied is listed in the reply's `defaulted` array. `tool_number` auto-allocates to the next free number in the project so M6 tool changes re-trigger; geometry belonging to another tool type is stored as zero rather than a misleading placeholder. Returns the new tool index."
    )]
    async fn add_tool(&self, Parameters(param): Parameters<AddToolParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddTool(param)))
                .await,
        )
    }

    #[tool(
        name = "add_tool_from_library",
        description = "Import a tool from a library catalog into the loaded project as a snapshot (the project keeps its own copy, so later catalog edits don't change it). Identify the tool by `catalog` + `index` from `list_tool_library`. If the catalog's `tool_number` is already used in this project it is reallocated to the next free number and the reply reports both — duplicate tool numbers collapse M6 tool changes on export. Returns the new project tool index for use with `add_toolpath`."
    )]
    async fn add_tool_from_library(
        &self,
        Parameters(param): Parameters<AddToolFromLibraryParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::AddToolFromLibrary(param)))
                .await,
        )
    }

    #[tool(
        name = "remove_tool",
        description = "Remove a tool by index. Fails if any toolpath still references the tool."
    )]
    async fn remove_tool(&self, Parameters(param): Parameters<RemoveToolParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::RemoveTool(param)))
                .await,
        )
    }

    #[tool(
        name = "set_stock_config",
        description = "Set stock geometry and material. Every field is optional — omit one to leave it unchanged. Dimensions x/y/z (mm); origin_x/origin_y/origin_z (mm, the stock spans origin..origin+size, so origin_z is the stock BOTTOM and a 2D job normally wants origin_z = -z to put the top at Z=0); material by name (\"White Oak\", \"Baltic Birch Plywood\", \"MDF\", \"Acrylic\", \"Aluminum 6061-T6\" — every feed, chipload band and power estimate depends on it, and an unknown or ambiguous name is refused with candidates rather than guessed). padding (mm, >= 0): the margin auto-fit adds on each side of the model; it does not clear auto_from_model. SETTING ANY DIMENSION OR ORIGIN CLEARS `auto_from_model`, and the reply says so under `auto_from_model`: otherwise the next import_model or model change silently re-derives the stock from the union of every model's bounding box and overwrites what you just set. Pass auto_from_model explicitly to override that. Invalidates simulation — re-run to update."
    )]
    async fn set_stock_config(&self, Parameters(param): Parameters<SetStockConfigParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetStockConfig(param)))
                .await,
        )
    }

    #[tool(
        name = "plan_multitool_finishing",
        description = "Plan a multi-tool island finishing chain. Takes a ladder of library tool ids (order irrelevant — the planner sorts coarse to fine on TIP-sphere radius, never envelope radius) and emits one enabled unified_finish operation per tier into `setup_index`, each confined to the islands that tier's tool is the smallest one able to reach at `tolerance_mm`, each stamped with a `planner_origin` provenance so an emitted tier is distinguishable from a hand-authored op. Tier 0 cuts fresh stock; every later tier takes the remaining stock of the one before it. Re-planning the same setup REPLACES the previous chain (its ids come back under `replaced`) and leaves hand-authored ops alone. The residual is the difference of the surfaces the tools form (the core plan default `formed` since 2026-12-06: it has no slope bias, so gentle slopes stay with the coarse tool and steep concave ground goes to the fine one), and small enclosed holes in a fine tier's islands are filled (core DEFAULT_PLAN_FILL_HOLES_MM2); neither is a dial here. Fine tiers carry no lead arcs, and a fine scallop tier links rings up to 40 mm apart. `tier_feeds` is REQUIRED: one entry per tier, ladder order (coarse to fine), each \"suggest\" or {\"set\": {\"feed_rate_mm_min\": .., \"spindle_rpm\": ..}}. The plan refuses without it, because the operator chooses per tier whether Suggest or their own feed and RPM cut it (operator ruling 2026-12-06; no answer is pre-selected): ask the operator, do not pick. A set feed and RPM take the stamp of a hand edit; Suggest still writes the plunge and ramp rates. Other dials, all optional, defaulting to the core planner constants: cell_mm 0.4 (plan in the 0.3-0.6 band, NEVER 0.15 — the map is O(cells) in time and memory, ~125 s per tool at that cell), tolerance_mm 0.05, margin_mm 0.5, cusp_height_mm 0.03 (ONE number for the whole ladder — an equal cusp is what makes a tier seam blend instead of stepping), coarseness 1.0 (below 1 = many small islands, above 1 = few large), overlap_mm 2.0 (seam blend band), max_regions_per_tier 24. model_id may be omitted only when the project has exactly one model. Planning is CHEAP: no tier map is built here, boundaries resolve lazily at generation. The emitted chain is NOT generated — call generate_all with fixpoint on and a simulation_resolution_mm to run the whole rest-stock ladder in one call. To SEE which tool would get which territory before anything is emitted, call `preview_tier_map` first with the same dials — it takes the identical argument set, modifies nothing, and can write a compact SVG."
    )]
    async fn plan_multitool_finishing(
        &self,
        Parameters(spec): Parameters<PlanMultitoolFinishingParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::PlanMultitoolFinishing { spec })
                .await,
        )
    }

    #[tool(
        name = "preview_tier_map",
        description = "Look before you emit: build the multi-tool tier map and its per-tier islands for a ladder of library tool ids and REPORT the territory, without emitting an operation, changing a parameter, or generating anything — the reply's `modified` is always false. Takes the same dial set as plan_multitool_finishing (cell_mm 0.4, tolerance_mm 0.05, margin_mm 0.5, cusp_height_mm 0.03, coarseness 1.0, overlap_mm 2.0, max_regions_per_tier 24, the formed residual and the plan hole fill), so a preview and the plan that follows describe the same job. Replies with per-tier rows — tool, cusp radius, island count, raw island count before filtering, owned area mm2, and what the island cap did — plus map stats (cell size, grid size, tier count, cells no tool reaches). Pass `svg_path` (absolute, ending .svg, parent directory must already exist — it is not created) to also write a compact top-down SVG: one group per fine tier, owned islands filled, the overlap band stroked, POLYGONS ONLY so a 64-island board is tens of KB rather than the 948 MB the interactive HTML path produced. UNLIKE the planner this does real work — a full-grid drop-cutter residual walk, roughly 8 s at 0.6 mm cells and 31 s at 0.3 mm on a 200 mm board, faster when the tier-map cache is warm; never preview at 0.15 mm."
    )]
    async fn preview_tier_map(&self, Parameters(spec): Parameters<PreviewTierMapParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::PreviewTierMap { spec })
                .await,
        )
    }

    #[tool(
        name = "set_boundary_config",
        description = "Set the machining boundary for a toolpath. Sources: 'stock', 'model_silhouette', 'selection' (requires selection — the rules and picks whose closed regions bound the toolpath, holes kept, as the project file holds them; the closed shapes of model 3 are {\"rules\": [{\"source\": {\"model\": 3}, \"filter\": {\"kinds\": {\"only\": [\"loop\", \"circle\"]}}}]}; a rule can read a model other than the toolpath's own; holes=true inverts it: the toolpath cuts inside the holes of the regions, for example the area inside an edge band, and stays off the regions, and generation refuses when the regions have no hole; a selection that resolves to no closed region refuses), 'derived_rest_regions' (requires source_toolpath_id — the id of another toolpath whose regions supply the boundary: its rest analysis, or the pieces a Geodesic Adaptive rough left; any operation attaches them when its rest analysis is enabled and the project carries a mesh). Containment: 'center', 'inside', 'outside'. Invalidates cached result."
    )]
    async fn set_boundary_config(
        &self,
        Parameters(param): Parameters<SetBoundaryConfigParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetBoundaryConfig(param)))
                .await,
        )
    }

    #[tool(
        name = "set_rest_analysis_config",
        description = "Run the rest-depth detector on this toolpath after it generates. It attaches a heatmap grid and the machining regions another toolpath can use as a `derived_rest_regions` boundary. On a Geodesic Adaptive rough the regions are the pieces it left. It emits no pencil centerline toolpath. `reference_tool_id` names a library tool as the reference; unset prefers the machined stock. `cell_mm`, `min_valley_depth` and `region_margin_mm` default to 0.5, 0.05 and 0.5 mm. `offset_stepover_mm` and `num_offset_passes` tune the fan the ROUTING criterion assumes; leave both unset for the canonical reach policy. The call invalidates the cached result."
    )]
    async fn set_rest_analysis_config(
        &self,
        Parameters(param): Parameters<SetRestAnalysisConfigParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetRestAnalysisConfig(
                param,
            )))
            .await,
        )
    }

    #[tool(
        name = "set_dressup_config",
        // CMP-17: the field list below is the one in
        // `DressupConfig::FIELD_DEFS`. `#[tool(description = ...)]` wants a
        // literal, so the list cannot be built here; the
        // `dressup_field_names_are_published` test holds this string against
        // the table and fails when a field is added without a word here.
        description = "Set dressup configuration for a toolpath. Pass a JSON object with dressup fields: entry_style, ramp_angle, helix_radius, helix_pitch, entry_clearance_mm, dogbone, dogbone_angle, lead_in_out, lead_radius, lead_in_feed_rate, lead_out_feed_rate, link_moves, link_max_distance, link_feed_rate, arc_fitting, arc_tolerance, segment_merge, segment_merge_tolerance, feed_optimization, feed_max_rate, feed_ramp_rate, optimize_rapid_order, max_depth_of_cut. ramp_angle is in degrees; null or \"rule\" = the rule of the stock material (Easel: 5 hardwood, 20 softwood, plywood, MDF). helix_radius is in mm; null = 0.3 x tool diameter (repo rule), and the engine caps every helix radius at the tool's flat bottom so the helix leaves no core. max_depth_of_cut (finishing ops only): a number in mm, \"auto\" (the vendor depth of the tool and the material) or null / \"off\"."
    )]
    async fn set_dressup_config(
        &self,
        Parameters(param): Parameters<SetDressupConfigParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetDressupConfig(param)))
                .await,
        )
    }

    #[tool(
        name = "set_dressup_field",
        description = "Update a single dressup field on a toolpath (partial patch). Accepts any field name from the DressupConfig schema. A value field is refused while its dressup is off — set the enable key (dogbone, lead_in_out, link_moves, arc_fitting, segment_merge) first."
    )]
    async fn set_dressup_field(
        &self,
        Parameters(param): Parameters<SetDressupFieldParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetDressupField(param)))
                .await,
        )
    }

    #[tool(
        name = "set_simulation_resolution",
        description = "Set the project's ONE stored simulation resolution. Every simulation (run_simulation, the generate_all plan, the GUI) and every rest operation's stock uses it, and the project file saves it. Pass resolution_mm for a fixed cell in mm; omit it for auto (the finer of the smallest tool's radius / 5 and the rest tool's tip radius / 5, over the whole project). A new value drops the simulation and every rest result recorded at the old cell; the reply lists them under stale_toolpaths."
    )]
    async fn set_simulation_resolution(
        &self,
        Parameters(param): Parameters<SetSimulationResolutionParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetSimulationResolution(
                param,
            )))
            .await,
        )
    }

    #[tool(
        name = "set_feed_modulation",
        description = "Set the project's ONE stored feed modulation switch (operator rulings 2026-11-15). mode: off, cap_only or full. cap_only (the default of every project): each simulation (run_simulation, the generate_all plan, the GUI) lowers the feed of a move where a limit is exceeded and never raises a feed, so no move runs above the feed that generation gave it. full: each simulation sets each move to the highest feed that every limit allows; that feed can be above the stated feed, and export_gcode then carries the warning export.feed_above_stated for the op. off: no simulation changes a feed. In cap_only and full no load cap takes a move below its rubbing floor; a move held there is counted, and export_gcode warns (export.feed_held_at_floor). The machine force budget sets no feed while it is advisory. A new value drops the simulation, and each result that holds modulated feeds takes its planned feeds back at once (restored_toolpaths in the reply). The project file saves the value ([job.simulation] feed_modulation = \"off\" | \"cap_only\" | \"full\"; a file with no key reads as cap_only). project_summary reads it back as feed_modulation."
    )]
    async fn set_feed_modulation(
        &self,
        Parameters(param): Parameters<SetFeedModulationParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetFeedModulation(param)))
                .await,
        )
    }

    #[tool(
        name = "set_toolpath_enabled",
        description = "Enable or disable a toolpath for generation and simulation."
    )]
    async fn set_toolpath_enabled(
        &self,
        Parameters(param): Parameters<SetToolpathEnabledParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetToolpathEnabled(param)))
                .await,
        )
    }

    #[tool(
        name = "reorder_toolpath",
        description = "Move one toolpath inside the plan order of its setup: the GUI's drag in the toolpath list. Both indices are `list_toolpaths` indices of the same setup. Downward the toolpath lands just after the target, upward just before it. The results built on the moved stock go stale and the simulation drops. Use it to put a planner chain before an outline profile."
    )]
    async fn reorder_toolpath(
        &self,
        Parameters(param): Parameters<ReorderToolpathParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::ReorderToolpath(param)))
                .await,
        )
    }

    #[tool(
        name = "set_stock_source",
        description = "Set where a toolpath's material comes from. `fresh` starts from raw stock. `from_remaining_stock` starts from the simulated stock of the prior enabled operations, and adds a Stock dependency edge. The call invalidates the toolpath result."
    )]
    async fn set_stock_source(&self, Parameters(param): Parameters<SetStockSourceParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetStockSource(param)))
                .await,
        )
    }

    #[tool(
        name = "set_spindle_strategy",
        description = "Set the project-level spindle policy that drives the Feeds & Speeds Suggest path. `strategy` is 'match_chart' (default — use the chart RPM of the vendor row; a row that prints none (flat end mill in wood) holds its chip and rises to the first limit) or 'constant_chip' (hold the chip per tooth and raise the RPM to the first named limit: the RPM ceiling, the spindle maximum, the cutting feed limit, the Z axis rate on a drill, the spindle power, the vendor RPM maximum; the feed scales with it; the machine must state its axis rates and accelerations, else Suggest refuses with the named gap and generation still runs). The old token 'max_speed' is gone. `rpm_ceiling` (optional) is the operator's RPM ceiling ([job.post] spindle_rpm_ceiling). It holds every recommended RPM under each strategy: an RPM above it comes down to it, and the feed follows at the held chip. An op that stores an RPM above it keeps the RPM, and the export warns. 0 refuses, a value above the spindle maximum is kept and the reply carries a `warning`; null means that 'constant_chip' does not rise above the chart RPM. get_suggest_rationale prints the choice in `basis.rpm`. Affects every Suggest call across the project on the next frame; existing toolpath param values are NOT mutated by this call — invoke get_toolpath_params or run Suggest to see the new recommendations. Mirrors the GUI's Feeds & Speeds modal radio toggle."
    )]
    async fn set_spindle_strategy(
        &self,
        Parameters(param): Parameters<SetSpindleStrategyParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetSpindleStrategy(param)))
                .await,
        )
    }

    #[tool(
        name = "apply_feeds",
        description = "Apply the Feeds & Speeds recommendation to one toolpath through the SAME validated funnel the GUI uses. It REFUSES a tool x operation pairing `validate_tool_for_operation` declines (e.g. a flat end mill on a scallop finish) and returns the refusal instead of writing. Suggest never writes the cut by itself (K2b, ruling Q4): with no `pick` it writes the speeds (feed, plunge, RPM, ramp feed) for the cut the op keeps, and no geometry moves. `pick` writes a point of the safe envelope (`get_safe_envelope`), then the speeds at it: `\"proposal\"` (the envelope proposal, min(stated, binding cap): the GUI Apply all), `{\"point\": {\"ap_mm\": ..., \"ae_mm\": ...}}` or `{\"peck\": {\"mm\": ...}}`. A pick CHANGES THE CUT: re-simulate afterwards. A point outside the envelope is written and warns (`project.outside_envelope`, it names the binding limit). The reply names the rules with no source (F201) that the written values read; the apply is their acceptance. Contrast `set_toolpath_param`, which writes a raw number with no validation. Marks the toolpath stale; regenerate to apply."
    )]
    async fn apply_feeds(
        &self,
        Parameters(ApplyFeedsParam { index, pick }): Parameters<ApplyFeedsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::ApplyFeeds { index, pick })
                .await,
        )
    }

    // ── Compute tools ────────────────────────────────────────────────

    #[tool(
        name = "generate_toolpath",
        description = "Generate a single toolpath by index. The call first makes this operation's dependencies current, then generates it. Returns move count and distances. By default waits indefinitely for generation to finish; pass `timeout_s` to bound the wait — on timeout the call returns a `status: \"running\"` response instead of blocking (the generate is NOT cancelled, it keeps running in the background). While it runs, `generation_status` reports the stage and elapsed time live, `list_toolpaths` answers from a snapshot, and `cancel_generation` aborts it — all three are served off the GUI frame loop and answer within a second."
    )]
    async fn generate_toolpath(
        &self,
        Parameters(GenerateToolpathParam { index, timeout_s }): Parameters<GenerateToolpathParam>,
        meta: Meta,
        peer: Peer<RoleServer>,
    ) -> String {
        Self::format_result(
            self.send_with_progress(
                McpRequestKind::GenerateToolpath { index },
                meta,
                Some(peer),
                timeout_s.map(Duration::from_secs),
            )
            .await,
        )
    }

    #[tool(
        name = "generate_all",
        description = "Generate every enabled toolpath. The call plans the work over the dependency edges: it simulates a setup prefix when an operation starts from remaining stock, then generates that operation. A project reaches a fully generated state in ONE call. Every simulation of the plan runs at the project's ONE stored cell (`set_simulation_resolution`); pass `simulation_resolution_mm` to SET that value. Each simulation of the plan modulates the feeds of the simulated operations by the project's feed modulation switch (`set_feed_modulation`): cap_only (the default) lowers a feed where a limit is exceeded and never raises one; full sets each move to the highest feed that every limit allows, which can be above the stated feed; off changes no feed. When an enabled operation starts from remaining stock and the stored cell is too coarse for it, the call refuses rather than guess a cell size, because collision counts and engagement both move with it; pass `fixpoint: false` to plan no simulation at all. An operation that already holds a current result is not generated again. The reply counts `generated`, `already_current` (not generated because current) and `enabled` (every enabled operation), separates `errors` (genuine failures) from `awaiting_prior_stock` (operations still waiting, each naming what it waits for), and reports `steps` and `simulations`. The call does not change any toolpath's `debug_options`; `get_generation_debug_trace` answers after it anyway. The call waits indefinitely. Pass `timeout_s` to bound the wait; on timeout the reply says `status: \"running\"` and generation continues. Read `generation_status` for live progress. Call `cancel_generation` to stop it."
    )]
    async fn generate_all(
        &self,
        Parameters(GenerateAllParam {
            timeout_s,
            fixpoint,
            simulation_resolution_mm,
        }): Parameters<GenerateAllParam>,
        meta: Meta,
        peer: Peer<RoleServer>,
    ) -> String {
        Self::format_result(
            self.send_with_progress(
                McpRequestKind::GenerateAll {
                    fixpoint,
                    simulation_resolution_mm,
                },
                meta,
                Some(peer),
                timeout_s.map(Duration::from_secs),
            )
            .await,
        )
    }

    /// A/M12 test seam: the `generate_all` tool body with the rmcp `Peer`
    /// made optional. An rmcp `Peer` cannot be constructed outside a live
    /// service, and the acceptance gate requires driving
    /// generate -> status -> cancel over *this* surface rather than the
    /// library API underneath it. Behaviourally identical to the tool call
    /// except that no progress notifications are emitted.
    pub async fn generate_all_without_peer(
        &self,
        timeout_s: Option<u64>,
        fixpoint: Option<bool>,
        simulation_resolution_mm: Option<f64>,
    ) -> String {
        Self::format_result(
            self.send_with_progress(
                McpRequestKind::GenerateAll {
                    fixpoint,
                    simulation_resolution_mm,
                },
                Meta::new(),
                None,
                timeout_s.map(Duration::from_secs),
            )
            .await,
        )
    }

    #[tool(
        name = "cancel_generation",
        description = "Cancel whatever toolpath generation is currently in flight (the toolpath compute lane) — the fix for a runaway generate_toolpath/generate_all call that would otherwise hang indefinitely. Served on the MCP server thread, never queued behind the GUI frame loop, so it answers and sets the cancel flag whatever the GUI is doing. It sets a flag: the worker stops at its next cancellation checkpoint, which is not instantaneous. `was_busy` describes the lane at the moment you asked. The cancelled toolpath's status reverts to pending (not Done); any pending generate_toolpath/generate_all call for it resolves on its own shortly after with a cancelled outcome."
    )]
    pub async fn cancel_generation(&self) -> String {
        build_cancel_generation_response(&self.generation.request_cancel(), self.reads.frame_loop())
    }

    #[tool(
        name = "generation_status",
        description = "What the toolpath compute lane is doing RIGHT NOW: lane state, the in-flight toolpath index and id, the planner stage, seconds elapsed, and how many jobs are queued behind it. Read live off the lane on the MCP server thread — it answers whatever the GUI is doing, so it is the call to reach for when a generate_toolpath/generate_all is taking longer than expected and you need to attribute the cost to an operation before deciding whether to cancel_generation. A null `stage` means the operation publishes no stages, not that the lane is stalled; watch `elapsed_s` and `stage` across two calls to see progress. ALSO carries `frame_loop`: an idle lane does NOT mean your call finished — if `frame_loop.healthy` is false, the GUI window is not repainting and every MCP request plus every generate_all round handoff is stranded until it is visible again. `plan` reports the step a Generate All is on, and whether that step is a simulation. A null `plan` means no plan runs. `budget` reports the memory budget of the heavy lanes: `limit_bytes` (null means no limit), `source` (\"default half of RAM\", \"settings file\" or \"unlimited\"; File > Preferences writes the settings file), `reserved_bytes` (the estimates of the running heavy jobs in the ledger) and `process_rss_bytes` (the resident size of the GUI process now; null when the platform gives no reading). A heavy job with an estimate waits while RSS + reserved + estimate is over the limit."
    )]
    pub async fn generation_status(&self) -> String {
        build_generation_status_response(
            &self.generation.snapshot(),
            self.reads.frame_loop(),
            self.reads.plan().read(),
            &self.memory.read(),
        )
    }

    #[tool(
        name = "run_simulation",
        description = "Run tri-dexel stock simulation. Returns air cutting %, engagement, collisions, and verdict. The run modulates the feeds by the project's feed modulation switch (set_feed_modulation): cap_only (the default) lowers a feed where a limit is exceeded and never raises one; full sets each move to the highest feed that every limit allows, which can be above the stated feed; off changes no feed. Pass feed_modulation (off, cap_only, full) to SET that stored switch before the run; a new value puts the planned feeds back in each modulated result first."
    )]
    async fn run_simulation(
        &self,
        Parameters(SimulationParam {
            resolution,
            feed_modulation,
        }): Parameters<SimulationParam>,
        meta: Meta,
        peer: Peer<RoleServer>,
    ) -> String {
        Self::format_result(
            self.send_with_progress(
                McpRequestKind::RunSimulation {
                    resolution,
                    feed_modulation,
                },
                meta,
                Some(peer),
                None,
            )
            .await,
        )
    }

    #[tool(
        name = "collision_check",
        description = "Run a holder/shank collision check for a specific toolpath. Requires the toolpath to be generated first. Returns collision count, positions, and minimum safe stickout."
    )]
    async fn collision_check(
        &self,
        Parameters(CollisionCheckParam { index }): Parameters<CollisionCheckParam>,
        meta: Meta,
        peer: Peer<RoleServer>,
    ) -> String {
        Self::format_result(
            self.send_with_progress(
                McpRequestKind::CollisionCheck { index },
                meta,
                Some(peer),
                None,
            )
            .await,
        )
    }

    #[tool(
        name = "compare_rest_with_fresh",
        description = "Compare a rest operation (stock source: remaining stock) with the same operation on fresh stock. Generates the fresh twin once (one more generation of the op, no simulation) and answers both cycle times in one measure: the simulator's cycle-time model at the commanded feeds. The comparison is recorded; while it stays current (the op is not edited or regenerated), the simulation triage reports project.rest_slower_than_fresh (Info) when rest is slower. Generate the rest op first."
    )]
    async fn compare_rest_with_fresh(
        &self,
        Parameters(CompareRestWithFreshParam { index }): Parameters<CompareRestWithFreshParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::CompareRestWithFresh { index })
                .await,
        )
    }

    // ── Simulation scrubbing tools ──────────────────────────────────

    #[tool(
        name = "sim_jump_to_move",
        description = "Jump the simulation playback to a specific move index. Updates the GUI viewport in real-time. Use after run_simulation to scrub through the cutting process. Move 0 is the start, total_moves is the end."
    )]
    async fn sim_jump_to_move(
        &self,
        Parameters(SimJumpToMoveParam { move_index }): Parameters<SimJumpToMoveParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::SimJumpToMove(
                SimJumpToMoveArgs { move_index },
            )))
            .await,
        )
    }

    #[tool(
        name = "sim_jump_to_start",
        description = "Jump the simulation playback to the very start (move 0). Convenience shortcut for sim_jump_to_move(0)."
    )]
    async fn sim_jump_to_start(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::SimJumpToStart(NoArgs)))
                .await,
        )
    }

    #[tool(
        name = "sim_jump_to_end",
        description = "Jump the simulation playback to the very end (last move). Convenience shortcut for sim_jump_to_move(total_moves)."
    )]
    async fn sim_jump_to_end(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::SimJumpToEnd(NoArgs)))
                .await,
        )
    }

    // ── Per-toolpath simulation scrubbing tools ───────────────────────

    #[tool(
        name = "sim_scrub_toolpath",
        description = "Scrub the simulation to a percentage position within a specific toolpath. Returns the computed move index, toolpath name, and total moves in that toolpath. Requires a simulation to have been run first."
    )]
    async fn sim_scrub_toolpath(
        &self,
        Parameters(SimScrubToolpathParam { index, percent }): Parameters<SimScrubToolpathParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::SimScrubToolpath(
                SimScrubToolpathArgs { index, percent },
            )))
            .await,
        )
    }

    #[tool(
        name = "sim_jump_to_toolpath_start",
        description = "Jump the simulation to the first move of a specific toolpath. Convenience shortcut for sim_scrub_toolpath(index, 0.0)."
    )]
    async fn sim_jump_to_toolpath_start(
        &self,
        Parameters(SimJumpToToolpathBoundaryParam { index }): Parameters<
            SimJumpToToolpathBoundaryParam,
        >,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::SimJumpToToolpathStart(
                SimJumpToToolpathStartArgs { index },
            )))
            .await,
        )
    }

    #[tool(
        name = "sim_jump_to_toolpath_end",
        description = "Jump the simulation to the last move of a specific toolpath. Convenience shortcut for sim_scrub_toolpath(index, 100.0)."
    )]
    async fn sim_jump_to_toolpath_end(
        &self,
        Parameters(SimJumpToToolpathBoundaryParam { index }): Parameters<
            SimJumpToToolpathBoundaryParam,
        >,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::SimJumpToToolpathEnd(
                SimJumpToToolpathEndArgs { index },
            )))
            .await,
        )
    }

    // ── Screenshot tools ─────────────────────────────────────────────

    #[tool(
        name = "screenshot_simulation",
        description = "Export simulated stock as a 6-view composite PNG (default) or interactive 3D HTML. Run simulation first. Use .png for agent-viewable images, .html for interactive browser views."
    )]
    async fn screenshot_simulation(
        &self,
        Parameters(ScreenshotSimParam {
            path,
            width,
            height,
            checkpoint,
            include_toolpaths,
        }): Parameters<ScreenshotSimParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::ScreenshotSimulation(
                ScreenshotSimulationArgs {
                    path,
                    width,
                    height,
                    checkpoint,
                    include_toolpaths,
                },
            )))
            .await,
        )
    }

    #[tool(
        name = "screenshot_toolpath",
        description = "Export a single generated toolpath as a 6-view composite PNG or interactive 3D HTML. Green = cutting, orange = rapid. Use show_stock=true to overlay on dimmed machined stock for context."
    )]
    async fn screenshot_toolpath(
        &self,
        Parameters(ScreenshotToolpathParam {
            index,
            path,
            width,
            height,
            show_stock,
            include_rapids,
            reach_overlay,
        }): Parameters<ScreenshotToolpathParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::ScreenshotToolpath(
                ScreenshotToolpathArgs {
                    index,
                    path,
                    width,
                    height,
                    show_stock,
                    include_rapids,
                    reach_overlay,
                },
            )))
            .await,
        )
    }

    #[tool(
        name = "reach_map",
        description = "Does this tool's tip fit into the valleys? For one FINISHING toolpath (a mesh operation that is not a roughing pass), drop its cutter over the model surface and report which of that surface the tool can form inside the operation's tolerance and which it cannot. Replies with the area-weighted unreachable percentage, the worst gap in mm, the measured area against the model's total area, a gap histogram, and the grid the answer was taken on. Reads only — nothing is generated and no parameter moves. Three readings an agent must not get wrong. (1) `measured_area_mm2` well below `surface_area_mm2` is EXPECTED, not a fault: this is a top-down measure, so undersides and walls are NOT MEASURED, never `reachable` (the map measures the top-down surface up to the part outline); check `is_measured` before believing a clean percentage. (2) READ `grid_note` FIRST — it is the first line of the reply and it names the cell, the floor and the bar. `discretisation_floor_mm` is what this grid can resolve ON THIS SURFACE: the larger of the plane-only `profile_floor_mm` and the curvature term `curvature_floor_p95_mm`, which is the one that bites (order `cell^2 / (8 (rho - R))` on a concave feature of radius rho — 0.05 mm at a 0.645 mm cell, the whole default tolerance). When `tolerance_below_floor` is true the bar is UNDER the arithmetic. The grid's gap bias is NON-NEGATIVE — a minimum over a sampled CL set sits at or above the continuum minimum — so `unreachable_pct_of_measured_area` OVER-states: the true unreachable share is AT OR BELOW it, `unresolved_pct_of_measured_area` is the band the grid cannot classify either way, and `reached` is the sound side (a cell called reached really is formed). Raise the tolerance rather than reading the residual as tool geometry. Every percentage is 3D-SURFACE-AREA weighted over the measured population up to the part outline (`area_basis`); a planar or whole-board figure beside one of these is a different question and on a terrain that alone is 5 points. The CELL follows the tool's tip sphere and the model bbox and NEVER the tolerance, so a series of probes at moving tolerances is comparable; percentages from two different tools or models are not. (3) `tolerance_mm` defaults to the operation's own declared cusp / scallop height, else — for a raster finish on a spherical tip — the CUSP ITS OWN STEPOVER LEAVES, `R - sqrt(R^2 - (s/2)^2)` on the TIP radius, else 0.05 mm. Never `stock_to_leave`, which is an intended offset rather than a bar. `tolerance_source` and `tolerance_note` say which rung applied; pass `tolerance_mm` to probe another. Cost: a cold map is a full-grid drop-cutter walk, roughly a second or two on a 200 mm board, and it shares its memo with the viewport overlay and with screenshot_toolpath's `reach_overlay`, so the second call on the same key is free."
    )]
    async fn reach_map(
        &self,
        Parameters(ReachMapParam {
            index,
            tolerance_mm,
            histogram_bins,
        }): Parameters<ReachMapParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::ReachMap {
                spec: ReachMapParam {
                    index,
                    tolerance_mm,
                    histogram_bins,
                },
            })
            .await,
        )
    }

    #[tool(
        name = "screenshot_gui",
        description = "Capture the FULL application window — all panels, menus, tabs, and open modals — to a PNG file (unlike screenshot_simulation/screenshot_toolpath, which render the 3D scene offscreen without the surrounding UI). Optional width/height (logical points) resize the window before capture; the new size persists afterwards (it is not restored). The capture lands 1-2 frames after the request. Pair with set_ui_view to navigate to the surface you want to capture first."
    )]
    async fn screenshot_gui(
        &self,
        Parameters(ScreenshotGuiParam {
            path,
            width,
            height,
        }): Parameters<ScreenshotGuiParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::ScreenshotGui(
                ScreenshotGuiArgs {
                    path,
                    width,
                    height,
                },
            )))
            .await,
        )
    }

    #[tool(
        name = "ui_input",
        description = "Play synthetic pointer and keyboard input in the GUI window, so you can open a menu, a drop-down list, a drawer, a tooltip or a wizard step and then photograph it. Pair with screenshot_gui: call ui_input, then screenshot_gui. `actions` is an ordered list of 1 to 16 objects, each named by `action`: {\"action\":\"move\",x,y} hovers; {\"action\":\"click\",x,y,button?: left|right|middle (default left),count?: 1|2 (default 1),modifiers?: {ctrl,shift,alt}}; {\"action\":\"drag\",from:[x,y],to:[x,y],button?}; {\"action\":\"scroll\",x,y,dx,dy} turns the wheel by dx, dy points; {\"action\":\"key\",key: escape|enter|tab|space|backspace|delete|arrow_up|arrow_down|arrow_left|arrow_right|home|end|page_up|page_down,modifiers?}; {\"action\":\"text\",text} types into the focused field; {\"action\":\"wait\",frames: 1..120} lets frames pass with a still pointer. `settle_frames` (default 2) lets frames pass after the last action before the reply. Coordinates are egui logical points in the window, the unit of the screenshot_gui width and height: a screenshot pixel divided by `pixels_per_point` gives them. A coordinate that is not finite or is outside the window is refused, and a refusal applies no action. A click is a real click: it can change the project. An open menu closes on {\"action\":\"key\",\"key\":\"escape\"} or on a click elsewhere. Do NOT click an item that opens a NATIVE file dialog (File > Import..., Open Job, Save Job on an unsaved project, an export Save): this tool cannot see or close that dialog. `wait` and `settle_frames` count frames, not time; with no vsync a frame can be very short, so a tooltip can need more frames, or a second call. One sequence runs at a time; a second call while one runs is refused. The reply comes after the last settle frame: {ok, frames, actions_applied, screen {width, height} in points, pixels_per_point, pointer [x,y] or null, popup_open (a popup or a menu is open; a tooltip does not count), wants_keyboard_input}. On a window that does not paint the call is refused, as screenshot_gui is."
    )]
    async fn ui_input(
        &self,
        Parameters(param): Parameters<rs_cam_mcp::server::UiInputParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::UiInput(ui_input_args(param))))
                .await,
        )
    }

    #[tool(
        name = "set_ui_view",
        description = "Navigate the GUI to a specific view so screenshot_gui can capture any UI surface. All params optional, applied in order: `workspace` switches the top-level workspace ('setup', 'toolpaths', 'simulation', 'readiness'); `toolpath_index` (0-based) selects that toolpath so its properties panel shows in the Toolpaths workspace; `properties_tab` activates a toolpath inspector tab ('geometry', 'passes', 'heights', 'linking' — requires a selected toolpath to be visible); `select` chooses a non-toolpath properties panel ('machine' for machine setup + kinematics + GRBL $$ import, or 'stock') and switches to the Setup workspace; `modal` opens a modal ('vendor_data': the vendor cutting data table of the selected toolpath's tool, 'export_wizard', 'tool_library', 'pin_wizard') or 'none' closes all modals (the load-warning modal and the pin wizard too); `overlays` switches viewport overlays as {\"<id>\": true|false} using the ids of the GUI's overlay registry, the rows of View ▸ Display (grid, model, stock_box, stock_solid, origin_axes, datum, obstacles, alignment_pins, flip_axis, curves, orientation_gizmo, cutting_moves, rapids, entry_markers, height_planes, tool_profile_ghost, span_entry/lead_out/link_bridge/dressup, rest_heatmap, tier_map, reach_map, simulated_stock, collisions, tool_deflection, generator_steps, active_step_highlight, stock_colour_solid/deviation/by_height, move_colour_palette/engagement/advance_per_tooth, selection_outline, selection_states, open_path_ends, boundary_outline) — applied after the workspace, echoed under overlays.applied, and REFUSED with the panel's own reason string under overlays.refused when the overlay cannot draw (nothing is silently dropped); `frame_items` (a list of match keys from `selection_status` or `list_model_items`) frames those items of the selected toolpath in the viewport and flashes them, as the GUI \"Show me\" does (a lost pick frames its stored position); `model_visibility` shows or hides models in the viewport as {\"<model id>\": true|false}, the eye of a GUI model row (a hidden model draws no mesh and no drawing; nothing else changes), echoed under model_visibility.applied and .refused; `camera` moves the viewport camera at once (no animation) as {\"preset\": top|bottom|front|back|right|left|iso, \"projection\": perspective|orthographic, \"fit\": model|selection, \"pose\": {\"target\": [x,y,z], \"distance\": mm, \"yaw_deg\": deg, \"pitch_deg\": deg}} — applied after frame_items in the order fit, preset, projection, pose (`fit: model` is Reset View; `fit: selection` frames the picked items of the selected toolpath, so pass toolpath_index in the same call or select one first); every field is checked before ANY part of the call applies and a refusal changes nothing: a non-finite number, distance outside [0.1, 50000] mm, pitch_deg outside +/-89.427, fit together with frame_items, fit selection with no selected toolpath with picked items, fit model with no model. `display_mode` sets the model look ('wireframe', 'shaded', 'shaded_with_edges'), the three-way Look control of the dock; it is refused with the dock's reason in Readiness and Simulation, while the model is off and on a project with no 3D model. `sim_inspector_tab` (P29-10) shows a Simulation inspector tab ('metrics', 'warnings', 'navigate', 'project'); `sim_cut_groups` ('open', 'closed') opens or closes the closed \"Cut groups\" drawer of the Metrics tab; the reply echoes `sim_inspector` {tab, cut_groups}. `card_limits` ('open', 'closed', P29-10 10f) opens or closes the closed \"Limits\" drawer of the Suggest card on the Passes tab; the reply echoes `card_limits` (true when open). `passes_charts` ('open', 'closed') opens or closes the \"Charts\" drawer of the Passes tab (the envelope plot and the nomogram; open by default; a closed drawer still shows the envelope caution); the reply echoes `passes_charts` (true when open). The reply always carries `display_mode` (the mode in force), `display_mode_refused` (the reason, or null), `camera` {target, distance, yaw_deg, pitch_deg, projection, fov_deg, view_preset or null, fit {min,max} or null} and `selection` (the focus kind: none, stock, post, machine, model, tool, setup, obstacle, toolpath). Preconditions: vendor_data needs a toolpath — pass toolpath_index in the same call or have one selected. Returns a JSON echo of the resulting view state. Changes render on the next frame, so call screenshot_gui after this returns."
    )]
    async fn set_ui_view(
        &self,
        Parameters(SetUiViewParam {
            workspace,
            toolpath_index,
            properties_tab,
            select,
            modal,
            overlays,
            frame_items,
            model_visibility,
            camera,
            display_mode,
            sim_inspector_tab,
            sim_cut_groups,
            card_limits,
            passes_charts,
        }): Parameters<SetUiViewParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Ui(UiCommand::SetUiView(SetUiViewArgs {
                workspace,
                toolpath_index,
                properties_tab,
                select,
                modal,
                overlays,
                frame_items: frame_items.map(|keys| keys.into_iter().map(Into::into).collect()),
                model_visibility,
                camera: camera.map(Into::into),
                display_mode: display_mode.map(Into::into),
                sim_inspector_tab,
                sim_cut_groups,
                card_limits,
                passes_charts,
            })))
            .await,
        )
    }

    #[tool(
        name = "import_machine_settings",
        description = "Import a GRBL `$$` settings dump onto the live machine profile (headless equivalent of the GUI Machine panel's '$$' import). Parses `$N=value` lines — `$11`→junction deviation, `$120/$121/$122`→per-axis acceleration, `$110/$111`→max feed — tolerating grblHAL `(description)` comments, CRLF, and unrelated settings. Writes only the settings the dump states; every other machine field (firmware, spindle plugin, jerk, unstated `$` values) keeps its value. Opts the cycle-time model into the acceleration-aware path and breaks any machine-library link. Returns a JSON summary of what was applied. Verify afterwards with inspect_machine."
    )]
    async fn import_machine_settings(
        &self,
        Parameters(param): Parameters<ImportMachineSettingsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::ImportMachineSettings(
                param,
            )))
            .await,
        )
    }

    #[tool(
        name = "set_machine_kinematics",
        description = "Set the live machine profile's kinematics directly, without a GRBL dump: per-axis acceleration (acceleration_x/y/z_mm_s2, GRBL $120/$121/$122), per-axis maximum rate (max_rate_x/y/z_mm_min, GRBL $110/$111/$112), junction_deviation_mm ($11), and optionally the isotropic fallback acceleration_mm_s2, max_junction_velocity_mm_min and jerk_mm_s3. Every field is optional and omitted fields keep their current value; when all three axis accelerations are given, the isotropic scalar follows their mean unless you pass one. Pass the acceleration triple and the rate triple whole, or patch one axis of a triple the machine already carries. Neither is cosmetic — acceleration drives the cycle-time integrator and the strategy ranking from `recommend_clearing_strategy`, and the max rates cap every move's cruise velocity, so a Z-dominant move runs at $112 (typically 1000 mm/min) instead of the X/Y travel rate. Breaks any machine-library link (the values become inline). For a raw `$$` dump use `import_machine_settings` instead. Verify with inspect_machine."
    )]
    async fn set_machine_kinematics(
        &self,
        Parameters(param): Parameters<SetMachineKinematicsParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetMachineKinematics(
                param,
            )))
            .await,
        )
    }

    #[tool(
        name = "set_machine_head",
        description = "Set the machine head (H1): the hard and soft parts above the tool holder face (collet nut, spindle shelf) and the optional dust shoe. Start from a preset (`bare_collet`, `dust_shoe`, `unmodelled`) or from the current head, then patch: `parts` (fixed parts, bottom first; omit diameter_mm for a shelf, which must be last), `mount_mm`, `shoe_parts` (brush end first), `normal_gap_mm` (the lowest gap the shoe solver gives, brush end above the bit end), `travel_min_mm`/`travel_max_mm` (brush-end range from the holder face, positive up; omit both when not known: then the solver has no upper limit), `remove_shoe`. Hard parts and shelves join every safety check (the obstacle step, the link ceiling, the simulation, collision_check); soft parts never block. A change of the fixed parts drops every result; a shoe-only change drops only the simulation. Verify with inspect_machine."
    )]
    async fn set_machine_head(&self, Parameters(param): Parameters<SetMachineHeadParam>) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetMachineHead(param)))
                .await,
        )
    }

    #[tool(
        name = "set_toolpath_shoe",
        description = "Set one toolpath's dust shoe setting (H1): `auto` (the shoe solver gives the lowest gap that keeps the hard shoe parts clear of the stock and the obstacles; Raised when no gap in the travel range clears), `gap` with `gap_mm` (a stated gap; one below the solver gap files a Caution and the simulation reports the strike), `raised` or `off`. The setting moves no toolpath; it drops the simulation. Read the solved setting per tool change with inspect_machine (`shoe_plan`)."
    )]
    async fn set_toolpath_shoe(
        &self,
        Parameters(param): Parameters<SetToolpathShoeParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::SetToolpathShoe(param)))
                .await,
        )
    }

    #[tool(
        name = "list_machine_library",
        description = "List the reusable machines in the per-user machine library (~/.config/rs_cam/machines/*.toml), each with a compact spec summary (name, max feed, and kinematics: per-axis acceleration + junction deviation when set). The library uses SNAPSHOT semantics like the tool library — import one with `load_machine_from_library` to COPY it into the project. Does NOT require a loaded project."
    )]
    async fn list_machine_library(&self) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::UiQuery(UiQuery::ListMachineLibrary(NoArgs)))
                .await,
        )
    }

    #[tool(
        name = "load_machine_from_library",
        description = "Snapshot-import a machine from the library (by name from `list_machine_library`) into the project: it is COPIED into the project's inline machine (no live link), becoming authoritative. Invalidates machine-dependent state. Verify with inspect_machine."
    )]
    async fn load_machine_from_library(
        &self,
        Parameters(param): Parameters<LoadMachineFromLibraryParam>,
    ) -> String {
        Self::format_result(
            self.send_request(McpRequestKind::Core(CoreRequest::LoadMachineFromLibrary(
                param,
            )))
            .await,
        )
    }
}

impl ServerHandler for EmbeddedCamServer {
    fn get_info(&self) -> ServerInfo {
        let mut info = ServerInfo::default();
        info.server_info.name = "rs-cam".into();
        info.server_info.version = "0.1.0".into();
        info.capabilities.tools = Some(rmcp::model::ToolsCapability { list_changed: None });
        info
    }
}
