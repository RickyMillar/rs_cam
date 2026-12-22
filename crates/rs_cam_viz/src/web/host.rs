//! The one thread that owns the application, and its clock.
//!
//! [`RsCamApp`] is not shared: each reader and each writer sends a closure
//! ([`Host::call`]) and the thread runs them in order, between two passes
//! of the application. So a read sees no half-done edit.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use crate::app::{McpDoor, RsCamApp};
use crate::io::app_settings::LoadedSettings;
use crate::mcp_bridge::RequestAuthor;
use crate::mcp_server::EmbeddedCamServer;

use super::views::Snapshot;

/// The pass interval while a worker runs. A worker posts its answer on a
/// channel and wakes nobody, as in the desktop application.
const BUSY_PASS: Duration = Duration::from_millis(15);
/// The pass interval with no work: notices expire and the auto generation
/// delay ends on this clock.
const IDLE_PASS: Duration = Duration::from_millis(200);
/// The shortest time between two state events.
const STATE_INTERVAL: Duration = Duration::from_millis(100);

/// A longer pass goes to the log at DEBUG: each reader waits for it.
const SLOW_PASS: Duration = Duration::from_millis(30);

type Job = Box<dyn FnOnce(&mut RsCamApp) + Send>;

enum Message {
    Job(Job),
    /// An MCP request waits in its channel.
    Wake,
}

/// The handle on the host thread. Cheap to clone.
#[derive(Clone)]
pub(super) struct Host {
    messages: Sender<Message>,
    door: McpDoor,
    state: tokio::sync::watch::Receiver<Arc<Snapshot>>,
}

/// The host thread does not run.
#[derive(Debug, thiserror::Error)]
pub(super) enum HostError {
    #[error("the application thread stopped")]
    Stopped,
    #[error("the application thread did not start: {0}")]
    Spawn(std::io::Error),
}

impl Host {
    /// Start the application on its own thread. `project` opens before the
    /// first state.
    pub(super) fn start(
        settings: LoadedSettings,
        project: Option<std::path::PathBuf>,
    ) -> Result<Self, HostError> {
        let (messages, inbox) = channel();
        let (ready_tx, ready_rx) = channel();
        std::thread::Builder::new()
            .name("rs-cam-host".into())
            .spawn(move || {
                let ctx = egui::Context::default();
                let (mut app, door) = RsCamApp::headless(&ctx, settings);
                if let Some(path) = project
                    && let Err(error) = app.controller.open_job_from_path(&path)
                {
                    app.controller.push_error(&error);
                }
                let (state_tx, state_rx) =
                    tokio::sync::watch::channel(Arc::new(app.web_snapshot(1)));
                if ready_tx.send((door, state_rx)).is_err() {
                    return;
                }
                run(&mut app, &ctx, &inbox, &state_tx);
            })
            .map_err(HostError::Spawn)?;
        let (door, state) = ready_rx.recv().map_err(|_closed| HostError::Stopped)?;
        Ok(Self {
            messages,
            door,
            state,
        })
    }

    /// Run `work` on the application, and give its answer.
    pub(super) async fn call<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut RsCamApp) -> T + Send + 'static,
    ) -> Result<T, HostError> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.messages
            .send(Message::Job(Box::new(move |app| {
                let _ = tx.send(work(app));
            })))
            .map_err(|_closed| HostError::Stopped)?;
        rx.await.map_err(|_closed| HostError::Stopped)
    }

    /// A tool server for one client. Each of its requests wakes the host
    /// thread at once.
    pub(super) fn tool_server(&self, author: RequestAuthor) -> EmbeddedCamServer {
        let messages = self.messages.clone();
        self.door
            .server()
            .with_author(author)
            .with_waker(Arc::new(move || {
                let _ = messages.send(Message::Wake);
            }))
    }

    pub(super) fn state(&self) -> tokio::sync::watch::Receiver<Arc<Snapshot>> {
        self.state.clone()
    }
}

fn run(
    app: &mut RsCamApp,
    ctx: &egui::Context,
    inbox: &Receiver<Message>,
    state: &tokio::sync::watch::Sender<Arc<Snapshot>>,
) {
    let mut published = Instant::now();
    // The last pass came too soon after an event to send its own.
    let mut unpublished = true;
    loop {
        let wait = if app.needs_pump_tick() {
            BUSY_PASS
        } else if unpublished {
            STATE_INTERVAL.saturating_sub(published.elapsed())
        } else {
            IDLE_PASS
        };
        let mut next = match inbox.recv_timeout(wait) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        while let Some(message) = next {
            match message {
                Message::Job(job) => job(app),
                Message::Wake => {}
            }
            next = inbox.try_recv().ok();
        }
        let start = Instant::now();
        app.host_pass(ctx);
        let passed = start.elapsed();
        unpublished = published.elapsed() < STATE_INTERVAL;
        if !unpublished {
            published = Instant::now();
            let seq = state.borrow().seq;
            let mut snapshot = app.web_snapshot(seq);
            if snapshot != **state.borrow() {
                snapshot.seq = seq + 1;
                state.send_replace(Arc::new(snapshot));
            }
        }
        if start.elapsed() > SLOW_PASS {
            tracing::debug!(
                pass_ms = passed.as_millis(),
                state_ms = (start.elapsed() - passed).as_millis(),
                "a slow pass of the host"
            );
        }
    }
}

impl RsCamApp {
    /// One pass of the application with no frame: what `draw_frame` does
    /// and no picture needs.
    pub(crate) fn host_pass(&mut self, ctx: &egui::Context) {
        self.off_frame_pump();
        self.controller.discharge_panel_side_effects();
        if self.controller.events_mut().is_empty() {
            if let Some(undo) = self.host_undo.as_mut() {
                let _ = undo.take_unsettled();
            }
        } else {
            // A request can leave its edit to a view event
            // (`add_toolpath_via_gui`). The step then closes here.
            let origin = self
                .host_undo
                .as_mut()
                .and_then(super::undo::HostUndo::take_unsettled);
            let step = origin.map(|(label, author)| self.open_step(label, author));
            self.handle_events(ctx);
            self.end_host_step(step);
            self.controller.discharge_panel_side_effects();
        }
        // The desktop uploads to the GPU here. The browser asks for its
        // data by key.
        let _ = self.controller.take_pending_upload();
        self.controller.gc_notifications();
        self.remember_recent_project();
    }
}
