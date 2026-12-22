//! The routes (`planning/web_ui_build_2026-12-23/API.md`).
//!
//! The server listens on the loopback address and nowhere else. A page of
//! another site can still send a request to a loopback address from the
//! browser of this machine, so [`own_page_only`] refuses a foreign `Host`
//! and a foreign `Origin`.

use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Component, Path as FilePath, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, Request, State};
use axum::http::{StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use rmcp::ServiceExt as _;
use rmcp::model::{CallToolRequestParams, RawContent, Tool};
use rmcp::service::{RoleClient, RunningService};
use rmcp::transport::streamable_http_server::StreamableHttpService;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rs_cam_core::ToolpathId;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::app::RsCamApp;
use crate::controller::Severity;
use crate::io::app_settings::LoadedSettings;
use crate::mcp_bridge::RequestAuthor;
use crate::mcp_server::EmbeddedCamServer;

use super::bulk::{Answered, Bulk, Fineness};
use super::edits::Edit;
use super::export::{ExportView, Options, SaveExport, Saved};
use super::host::{Host, HostError};
use super::setup::{MaterialView, OutputView, SetupDetail};
use super::views::{Snapshot, notice_id};

/// What the program gives to [`serve`].
pub struct ServeOptions {
    /// The loopback port. `0` takes a free one.
    pub port: u16,
    /// The folder of the built page.
    pub page: PathBuf,
    /// The project to open first.
    pub project: Option<PathBuf>,
    pub settings: LoadedSettings,
}

/// The server did not start, or it stopped.
#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("the port is not free: {0}")]
    Listen(std::io::Error),
    #[error("{0}")]
    Host(String),
    #[error("the tool door did not open: {0}")]
    Tools(String),
    #[error("the server stopped: {0}")]
    Stopped(std::io::Error),
}

type Shared = Arc<Doors>;

struct Doors {
    host: Host,
    /// The browser's own MCP client, in this process. Each call goes through
    /// the same router and the same schema check as a call of an agent.
    tools: RunningService<RoleClient, ()>,
    catalog: Vec<Tool>,
    page: PathBuf,
    /// The run book pages of the last save.
    run_books: Mutex<Vec<PathBuf>>,
}

/// A refusal with its status.
struct Refusal(StatusCode, String);

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "ok": false, "error": self.1 }))).into_response()
    }
}

impl From<HostError> for Refusal {
    fn from(error: HostError) -> Self {
        Self(StatusCode::SERVICE_UNAVAILABLE, error.to_string())
    }
}

fn missing(error: String) -> Refusal {
    Refusal(StatusCode::NOT_FOUND, error)
}

fn refused(error: String) -> Refusal {
    Refusal(StatusCode::CONFLICT, error)
}

type Answer<T> = Result<T, Refusal>;

/// Serve until the process ends. `on_listen` gets the address.
pub async fn serve(
    options: ServeOptions,
    on_listen: impl FnOnce(SocketAddr),
) -> Result<(), ServeError> {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, options.port))
        .await
        .map_err(ServeError::Listen)?;
    let address = listener.local_addr().map_err(ServeError::Listen)?;
    let host = Host::start(options.settings, options.project)
        .map_err(|error| ServeError::Host(error.to_string()))?;
    let router = router(host, options.page).await?;
    on_listen(address);
    axum::serve(listener, router)
        .await
        .map_err(ServeError::Stopped)
}

fn mcp_service(
    server: EmbeddedCamServer,
) -> rmcp::handler::server::router::Router<EmbeddedCamServer> {
    let mut router = rmcp::handler::server::router::Router::new(server);
    router.tool_router = EmbeddedCamServer::into_tool_router();
    router
}

/// Every route on a running host.
pub(super) async fn router(host: Host, page: PathBuf) -> Result<Router, ServeError> {
    let (client_end, server_end) = tokio::io::duplex(1 << 20);
    let own = mcp_service(host.tool_server(RequestAuthor::User));
    tokio::spawn(async move {
        match own.serve(server_end).await {
            Ok(service) => {
                let _ = service.waiting().await;
            }
            Err(error) => tracing::error!("the tool door of the page stopped: {error}"),
        }
    });
    let tools = ().serve(client_end).await.map_err(|error| ServeError::Tools(error.to_string()))?;
    let catalog = tools
        .list_all_tools()
        .await
        .map_err(|error| ServeError::Tools(error.to_string()))?;
    let agent_host = host.clone();
    let agents = StreamableHttpService::new(
        move || Ok(mcp_service(agent_host.tool_server(RequestAuthor::Ai))),
        Arc::new(LocalSessionManager::default()),
        rmcp::transport::streamable_http_server::StreamableHttpServerConfig::default(),
    );
    let doors: Shared = Arc::new(Doors {
        host,
        tools,
        catalog,
        page,
        run_books: Mutex::default(),
    });
    Ok(Router::new()
        .route("/api/state", get(state))
        .route("/api/events", get(events))
        .route("/api/schema", get(schema))
        .route("/api/tools", get(tool_list))
        .route("/api/tool/{name}", post(tool))
        .route("/api/edit", post(edit))
        .route("/api/undo", post(undo))
        .route("/api/redo", post(redo))
        .route("/api/confirm", post(confirm))
        .route("/api/notice/{id}/dismiss", post(dismiss))
        .route("/api/toolpath/{id}", get(toolpath_detail))
        .route("/api/toolpath/{id}/flags", post(flags))
        .route("/api/project/new", post(new_project))
        .route("/api/files", get(files))
        .route("/api/recent", get(recent))
        .route("/api/setup/{id}", get(setup_detail))
        .route("/api/project-tool/{id}", get(project_tool))
        .route("/api/materials", get(materials))
        .route("/api/machine-presets", get(machine_presets))
        .route("/api/output", get(output))
        .route("/api/finish-plan", post(finish_plan))
        .route("/api/setup-sheet", get(setup_sheet))
        .route("/api/export", get(export).post(export_options))
        .route("/api/export/text/{at}", get(export_text))
        .route("/api/export/save", post(export_save))
        .route("/api/export/svg", get(export_svg))
        .route("/api/run-book/{at}", get(run_book))
        .route("/api/sim/run", get(sim_run))
        .route("/api/playback", post(playback))
        .route("/api/bulk/model/{id}", get(bulk_model))
        .route("/api/bulk/drawing/{id}", get(bulk_drawing))
        .route("/api/bulk/path/{id}", get(bulk_path))
        .route("/api/bulk/stock/start", get(bulk_start))
        .route("/api/bulk/stock/final", get(bulk_final))
        .route("/api/bulk/stock/after/{id}", get(bulk_after))
        .route("/api/bulk/load/{id}", get(bulk_load))
        .route("/api/bulk/time", get(bulk_time))
        .fallback(get(page_file))
        .with_state(doors)
        .nest_service("/mcp", agents)
        .layer(axum::middleware::from_fn(own_page_only)))
}

/// The name part of `host[:port]` is this machine.
fn is_loopback(authority: &str) -> bool {
    let name = authority
        .rsplit_once(':')
        .map_or(authority, |(name, _port)| name);
    matches!(name, "127.0.0.1" | "localhost" | "[::1]")
}

/// Refuse a request that a page of another site sent.
async fn own_page_only(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let text = |name: header::HeaderName| headers.get(name).map(|value| value.to_str());
    let host_ok = matches!(text(header::HOST), Some(Ok(host)) if is_loopback(host));
    let origin_ok = match text(header::ORIGIN) {
        None => true,
        Some(Ok(origin)) => origin.strip_prefix("http://").is_some_and(is_loopback),
        Some(Err(_)) => false,
    };
    if host_ok && origin_ok {
        next.run(request).await
    } else {
        Refusal(
            StatusCode::FORBIDDEN,
            "This server answers its own page only".to_owned(),
        )
        .into_response()
    }
}

/// The state now, not the state of the last event: a reader sees each write
/// that has its answer.
async fn state(State(doors): State<Shared>) -> Answer<Json<Snapshot>> {
    // The end of a large simulation holds the host for many seconds. The
    // last state then answers, so a page that opens shows the run.
    const PATIENCE: Duration = Duration::from_secs(1);
    let last = doors.host.state();
    let seq = last.borrow().seq;
    let live = doors.host.call(move |app| app.web_snapshot(seq));
    match tokio::time::timeout(PATIENCE, live).await {
        Ok(snapshot) => Ok(Json(snapshot?)),
        Err(_busy) => Ok(Json(Snapshot::clone(&last.borrow()))),
    }
}

async fn events(
    State(doors): State<Shared>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let mut receiver = doors.host.state();
    receiver.mark_changed();
    let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
        receiver.changed().await.ok()?;
        let now = Arc::clone(&receiver.borrow_and_update());
        let event = Event::default()
            .event("state")
            .json_data(&*now)
            .unwrap_or_default();
        Some((Ok(event), receiver))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn schema() -> Json<Value> {
    Json(json!(rmcp::schemars::schema_for!(Snapshot)))
}

async fn tool_list(State(doors): State<Shared>) -> Json<Value> {
    Json(json!({ "tools": doors.catalog }))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ToolCall {
    #[serde(default)]
    args: Map<String, Value>,
    toolpath_id: Option<usize>,
    gesture: Option<String>,
    #[serde(default)]
    detach: bool,
}

async fn tool(
    State(doors): State<Shared>,
    Path(name): Path<String>,
    Json(mut call): Json<ToolCall>,
) -> Answer<Response> {
    let Some(entry) = doors.catalog.iter().find(|tool| tool.name == name) else {
        return Err(missing(format!("No tool has the name {name}")));
    };
    let gesture = call.gesture.take();
    let wanted = call.toolpath_id;
    let index = doors
        .host
        .call(move |app| {
            if let Some(undo) = app.host_undo.as_mut() {
                undo.set_gesture(gesture);
            }
            wanted.map(|id| {
                app.controller
                    .state()
                    .session()
                    .find_toolpath_config_by_id(ToolpathId::from_wire(id))
                    .map(|(index, _)| index)
                    .ok_or_else(|| format!("No toolpath has the id {id}"))
            })
        })
        .await?;
    if let Some(index) = index {
        let index = index.map_err(refused)?;
        let properties = entry.input_schema.get("properties");
        let key = ["index", "toolpath_index"]
            .into_iter()
            .find(|key| properties.is_some_and(|all| all.get(key).is_some()))
            .ok_or_else(|| refused(format!("{name} takes no toolpath")))?;
        call.args.insert(key.to_owned(), json!(index));
    }
    if call.detach {
        let doors = Arc::clone(&doors);
        tokio::spawn(async move {
            let Err(error) = run_tool(&doors, name, call.args).await else {
                return;
            };
            let _ = doors
                .host
                .call(move |app| app.controller.push_notification(error, Severity::Warning))
                .await;
        });
        return Ok((
            StatusCode::ACCEPTED,
            Json(json!({ "ok": true, "result": null })),
        )
            .into_response());
    }
    Ok(match run_tool(&doors, name, call.args).await {
        Ok(result) => Json(json!({ "ok": true, "result": result })),
        Err(error) => Json(json!({ "ok": false, "error": error })),
    }
    .into_response())
}

async fn run_tool(doors: &Doors, name: String, args: Map<String, Value>) -> Result<Value, String> {
    let answer = doors
        .tools
        .call_tool(CallToolRequestParams::new(name).with_arguments(args))
        .await
        .map_err(|error| error.to_string())?;
    let mut text = String::new();
    let mut images = Vec::new();
    for part in &answer.content {
        match &part.raw {
            RawContent::Text(part) => text.push_str(&part.text),
            RawContent::Image(part) => {
                images.push(json!({ "mime": part.mime_type, "base64": part.data }));
            }
            RawContent::Resource(_) | RawContent::Audio(_) | RawContent::ResourceLink(_) => {}
        }
    }
    if answer.is_error == Some(true) {
        return Err(text);
    }
    if !images.is_empty() {
        return Ok(json!({ "text": text, "images": images }));
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

async fn edit(State(doors): State<Shared>, Json(edit): Json<Edit>) -> Answer<Json<Value>> {
    doors
        .host
        .call(move |app| {
            let ctx = egui::Context::default();
            app.run_edit(&ctx, edit)
        })
        .await?
        .map_err(refused)?;
    Ok(Json(json!({ "ok": true })))
}

async fn undo(State(doors): State<Shared>) -> Answer<Json<Value>> {
    let label = doors
        .host
        .call(crate::app::RsCamApp::host_undo_step)
        .await?;
    let label = label.ok_or_else(|| refused("Nothing to undo".to_owned()))?;
    Ok(Json(json!({ "ok": true, "label": label })))
}

async fn redo(State(doors): State<Shared>) -> Answer<Json<Value>> {
    let label = doors
        .host
        .call(crate::app::RsCamApp::host_redo_step)
        .await?;
    let label = label.ok_or_else(|| refused("Nothing to redo".to_owned()))?;
    Ok(Json(json!({ "ok": true, "label": label })))
}

#[derive(Deserialize)]
struct Confirm {
    accept: bool,
}

async fn confirm(
    State(doors): State<Shared>,
    Json(Confirm { accept }): Json<Confirm>,
) -> Answer<Json<Value>> {
    doors
        .host
        .call(move |app| {
            if app.controller.pending_plan_confirm().is_none() {
                return false;
            }
            if accept {
                app.controller.accept_plan_resolution();
            } else {
                app.controller.cancel_plan_resolution();
            }
            true
        })
        .await?
        .then(|| Json(json!({ "ok": true })))
        .ok_or_else(|| refused("No question is open".to_owned()))
}

async fn dismiss(State(doors): State<Shared>, Path(id): Path<u64>) -> Answer<Json<Value>> {
    doors
        .host
        .call(move |app| {
            let at = app
                .controller
                .notifications()
                .iter()
                .find(|notice| notice_id(notice.created_at) == id)
                .map(|notice| notice.created_at);
            if let Some(at) = at {
                app.controller.dismiss_notice(at);
            }
        })
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Flags {
    locked: Option<bool>,
    auto_regen: Option<bool>,
}

async fn flags(
    State(doors): State<Shared>,
    Path(id): Path<usize>,
    Json(flags): Json<Flags>,
) -> Answer<Json<Value>> {
    doors
        .host
        .call(move |app| {
            let gui = &mut app.controller.state_mut().gui;
            let runtime = gui.toolpath_rt.get_mut(&ToolpathId::from_wire(id))?;
            if let Some(locked) = flags.locked {
                runtime.locked = locked;
            }
            if let Some(auto_regen) = flags.auto_regen {
                runtime.auto_regen = auto_regen;
            }
            Some(())
        })
        .await?
        .ok_or_else(|| missing(format!("No toolpath has the id {id}")))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize, Default)]
struct NewProject {
    #[serde(default)]
    discard: bool,
}

async fn new_project(
    State(doors): State<Shared>,
    Json(NewProject { discard }): Json<NewProject>,
) -> Answer<Json<Value>> {
    doors
        .host
        .call(move |app| {
            if app.controller.state().gui.dirty && !discard {
                return Err("The project has changes that are not saved".to_owned());
            }
            app.controller.stop_work_for_a_restored_project();
            app.controller.new_project();
            app.clear_host_undo();
            Ok(())
        })
        .await?
        .map_err(refused)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct FilesQuery {
    dir: Option<PathBuf>,
    kind: String,
}

async fn files(
    State(doors): State<Shared>,
    Query(FilesQuery { dir, kind }): Query<FilesQuery>,
) -> Answer<Json<Value>> {
    let extensions: &[&str] = match kind.as_str() {
        "project" => &["toml"],
        "model" => &["stl", "step", "stp", "svg", "dxf"],
        "gcode" => &["nc", "gcode", "ngc", "tap"],
        "folder" => &[],
        _ => return Err(refused(format!("No file kind has the name {kind}"))),
    };
    let dir = match dir {
        Some(dir) => dir,
        None => {
            doors
                .host
                .call(|app| {
                    let file = app.controller.state().gui.file_path.clone();
                    file.and_then(|path| std::path::absolute(path).ok())
                        .and_then(|path| path.parent().map(FilePath::to_path_buf))
                        .or_else(|| std::env::current_dir().ok())
                        .unwrap_or_else(|| PathBuf::from("/"))
                })
                .await?
        }
    };
    let listing = tokio::task::spawn_blocking(move || list_folder(&dir, extensions))
        .await
        .map_err(|error| refused(error.to_string()))?;
    listing
        .map(Json)
        .map_err(|error| missing(error.to_string()))
}

fn list_folder(dir: &FilePath, extensions: &[&str]) -> std::io::Result<Value> {
    let dir = dir.canonicalize()?;
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        // `metadata` follows a link: a linked folder opens as a folder.
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let wanted = path
            .extension()
            .is_some_and(|own| extensions.iter().any(|e| own.eq_ignore_ascii_case(e)));
        if meta.is_dir() || wanted {
            entries.push((!meta.is_dir(), name.to_lowercase(), name, path, meta.len()));
        }
    }
    entries.sort();
    Ok(json!({
        "dir": dir,
        "parent": dir.parent(),
        "entries": entries
            .into_iter()
            .map(|(is_file, _, name, path, size)| {
                json!({ "name": name, "path": path, "dir": !is_file, "size": size })
            })
            .collect::<Vec<_>>(),
    }))
}

async fn recent(State(doors): State<Shared>) -> Answer<Json<Vec<PathBuf>>> {
    let paths = doors
        .host
        .call(|app| {
            let settings = &app.controller.state().app_settings;
            settings.paths.recent_projects.clone()
        })
        .await?;
    Ok(Json(paths))
}

async fn setup_detail(
    State(doors): State<Shared>,
    Path(id): Path<usize>,
) -> Answer<Json<SetupDetail>> {
    let found = doors.host.call(move |app| app.setup_detail(id)).await?;
    found.map(Json).map_err(missing)
}

async fn toolpath_detail(
    State(doors): State<Shared>,
    Path(id): Path<usize>,
) -> Answer<Json<super::detail::ToolpathDetail>> {
    let found = doors.host.call(move |app| app.toolpath_detail(id)).await?;
    found.map(Json).map_err(missing)
}

async fn project_tool(State(doors): State<Shared>, Path(id): Path<usize>) -> Answer<Json<Value>> {
    let found = doors.host.call(move |app| app.tool_detail(id)).await?;
    found.map(Json).map_err(missing)
}

async fn materials() -> Json<Vec<MaterialView>> {
    Json(super::setup::materials())
}

async fn machine_presets() -> Json<Vec<&'static str>> {
    Json(super::setup::machine_presets())
}

async fn output(State(doors): State<Shared>) -> Answer<Json<OutputView>> {
    Ok(Json(doors.host.call(|app| app.output_view()).await?))
}

/// The numbers of `preview_tier_map` and its picture. The tool writes the
/// picture to a file, so the file is a temporary one.
async fn finish_plan(
    State(doors): State<Shared>,
    Json(mut args): Json<Map<String, Value>>,
) -> Answer<Json<Value>> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let file =
        std::env::temp_dir().join(format!("rs_cam_plan_{}_{serial}.svg", std::process::id()));
    args.insert("svg_path".to_owned(), json!(file));
    let answer = run_tool(&doors, "preview_tier_map".to_owned(), args).await;
    let picture = tokio::task::spawn_blocking(move || {
        let text = std::fs::read_to_string(&file).ok();
        let _ = std::fs::remove_file(&file);
        text
    })
    .await
    .ok()
    .flatten();
    let plan = answer.map_err(refused)?;
    Ok(Json(json!({ "plan": plan, "svg": picture })))
}

async fn setup_sheet(State(doors): State<Shared>) -> Answer<Response> {
    let page = doors
        .host
        .call(|app| app.controller.export_setup_sheet_html())
        .await?;
    Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8")], page).into_response())
}

async fn export(State(doors): State<Shared>) -> Answer<Json<ExportView>> {
    Ok(Json(doors.host.call(RsCamApp::export_view).await?))
}

async fn export_options(
    State(doors): State<Shared>,
    Json(options): Json<Options>,
) -> Answer<Json<ExportView>> {
    let view = doors
        .host
        .call(move |app| {
            app.set_export_options(&options)?;
            Ok(app.export_view())
        })
        .await?
        .map_err(refused)?;
    Ok(Json(view))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextQuery {
    key: String,
}

async fn export_text(
    State(doors): State<Shared>,
    Path(at): Path<usize>,
    Query(TextQuery { key }): Query<TextQuery>,
) -> Answer<Response> {
    let text = doors
        .host
        .call(move |app| app.export_text(&key, at))
        .await?
        .map_err(refused)?;
    let head = [(header::CONTENT_TYPE, "text/plain; charset=utf-8")];
    Ok((head, text.to_string()).into_response())
}

async fn export_save(
    State(doors): State<Shared>,
    Json(save): Json<SaveExport>,
) -> Answer<Json<Saved>> {
    let saved = doors
        .host
        .call(move |app| app.save_export(&save))
        .await?
        .map_err(refused)?;
    if let Saved::Written { run_books, .. } = &saved
        && let Ok(mut pages) = doors.run_books.lock()
    {
        pages.clone_from(run_books);
    }
    Ok(Json(saved))
}

async fn export_svg(State(doors): State<Shared>) -> Answer<Response> {
    let svg = doors
        .host
        .call(|app| app.controller.export_svg_preview())
        .await?
        .map_err(|error| missing(error.to_string()))?;
    Ok(([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response())
}

/// A run book page of the last save. The server reads no other page.
async fn run_book(State(doors): State<Shared>, Path(at): Path<usize>) -> Answer<Response> {
    let page = doors
        .run_books
        .lock()
        .ok()
        .and_then(|pages| pages.get(at).cloned());
    let page = page.ok_or_else(|| missing("No save wrote this run book".to_owned()))?;
    let text = tokio::task::spawn_blocking(move || std::fs::read_to_string(page))
        .await
        .map_err(|error| refused(error.to_string()))?
        .map_err(|error| {
            tracing::debug!("run book: {error}");
            missing("The run book is not ready. Load this page again.".to_owned())
        })?;
    Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8")], text).into_response())
}

async fn sim_run(State(doors): State<Shared>) -> Answer<Response> {
    let run = doors
        .host
        .call(crate::app::RsCamApp::sim_run)
        .await?
        .map_err(missing)?;
    Ok(Json(run).into_response())
}

/// Encode off the application thread.
async fn bulk(found: Result<Bulk, String>) -> Answer<Response> {
    let bulk = found.map_err(missing)?;
    let bytes = tokio::task::spawn_blocking(move || bulk.finish())
        .await
        .map_err(|error| refused(error.to_string()))?;
    let headers = [
        (header::CONTENT_TYPE, "application/x-rscam"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, bytes).into_response())
}

#[derive(Deserialize)]
struct Playback {
    #[serde(rename = "move")]
    to: usize,
    /// The person plays or drags: the fast top surface is enough.
    #[serde(default)]
    moving: bool,
}

async fn playback(
    State(doors): State<Shared>,
    Json(Playback { to, moving }): Json<Playback>,
) -> Answer<Response> {
    stock(doors.host.call(move |app| app.playback(to, moving)).await?).await
}

#[derive(Deserialize)]
struct InSetup {
    setup: usize,
}

/// Which stock, and how fine its mesh must be.
#[derive(Deserialize)]
struct StockQuery {
    #[serde(default)]
    setup: usize,
    #[serde(default)]
    fineness: Fineness,
}

/// A stock answer. The mesh is made here, not on the host thread.
async fn stock(found: Result<Answered, String>) -> Answer<Response> {
    let work = found.map_err(missing)?;
    let made = tokio::task::spawn_blocking(move || work.bulk())
        .await
        .map_err(|error| refused(error.to_string()))?;
    bulk(made).await
}

async fn bulk_model(
    State(doors): State<Shared>,
    Path(id): Path<usize>,
    Query(InSetup { setup }): Query<InSetup>,
) -> Answer<Response> {
    bulk(
        doors
            .host
            .call(move |app| app.model_bulk(id, setup))
            .await?,
    )
    .await
}

async fn bulk_drawing(
    State(doors): State<Shared>,
    Path(id): Path<usize>,
    Query(InSetup { setup }): Query<InSetup>,
) -> Answer<Response> {
    bulk(
        doors
            .host
            .call(move |app| app.drawing_bulk(id, setup))
            .await?,
    )
    .await
}

async fn bulk_path(State(doors): State<Shared>, Path(id): Path<usize>) -> Answer<Response> {
    bulk(doors.host.call(move |app| app.path_bulk(id)).await?).await
}

async fn bulk_start(
    State(doors): State<Shared>,
    Query(StockQuery { setup, fineness }): Query<StockQuery>,
) -> Answer<Response> {
    stock(
        doors
            .host
            .call(move |app| app.start_stock(setup, fineness))
            .await?,
    )
    .await
}

async fn bulk_final(
    State(doors): State<Shared>,
    Query(StockQuery { setup, fineness }): Query<StockQuery>,
) -> Answer<Response> {
    stock(
        doors
            .host
            .call(move |app| app.final_stock(setup, fineness))
            .await?,
    )
    .await
}

async fn bulk_after(
    State(doors): State<Shared>,
    Path(id): Path<usize>,
    Query(StockQuery { fineness, .. }): Query<StockQuery>,
) -> Answer<Response> {
    stock(
        doors
            .host
            .call(move |app| app.stock_after(id, fineness))
            .await?,
    )
    .await
}

#[derive(Deserialize)]
struct LoadQuery {
    buckets: usize,
}

async fn bulk_load(
    State(doors): State<Shared>,
    Path(id): Path<usize>,
    Query(asked): Query<LoadQuery>,
) -> Answer<Response> {
    bulk(
        doors
            .host
            .call(move |app| app.load_bulk(id, asked.buckets))
            .await?,
    )
    .await
}

async fn bulk_time(State(doors): State<Shared>) -> Answer<Response> {
    bulk(doors.host.call(|app| app.time_bulk()).await?).await
}

/// A file of the built page.
async fn page_file(State(doors): State<Shared>, uri: Uri) -> Answer<Response> {
    let asked = uri.path().trim_start_matches('/');
    let asked = if asked.is_empty() {
        "index.html"
    } else {
        asked
    };
    let relative = FilePath::new(asked);
    let inside = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if !inside {
        return Err(missing("No such file".to_owned()));
    }
    let path = doors.page.join(relative);
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(path))
        .await
        .map_err(|error| refused(error.to_string()))?
        .map_err(|_absent| missing(format!("No file {asked}")))?;
    let kind = match relative.extension().and_then(|own| own.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("json" | "map") => "application/json",
        Some(_) | None => "application/octet-stream",
    };
    // Vite puts a content hash in each name under `assets/`.
    let cache = if asked.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let headers = [(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, cache)];
    Ok((headers, bytes).into_response())
}
