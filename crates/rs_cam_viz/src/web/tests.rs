//! The web host on the wire: each test starts the real server on a free
//! loopback port and speaks HTTP to it.

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{ServeOptions, serve};
use crate::io::app_settings::LoadedSettings;

struct Server {
    address: SocketAddr,
    folder: tempfile_dir::Dir,
    _runtime: tokio::runtime::Runtime,
}

/// A folder that goes away with the test.
mod tempfile_dir {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    pub(super) struct Dir(PathBuf);

    impl Dir {
        pub(super) fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "rs_cam_web_{}_{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        pub(super) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

struct Reply {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|_| panic!("not JSON: {}", String::from_utf8_lossy(&self.body)))
    }
}

/// A stock, a drawing and two tools, with no toolpath.
fn base_project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test_data/ux_2d_pocket.toml")
}

impl Server {
    fn start(project: Option<PathBuf>) -> Self {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let folder = tempfile_dir::Dir::new();
        let page = folder.path().join("page");
        std::fs::create_dir(&page).unwrap();
        std::fs::write(page.join("index.html"), "<p>page</p>").unwrap();
        std::fs::write(folder.path().join("secret"), "no").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let options = ServeOptions {
            port: 0,
            page,
            project,
            // No settings file: a test writes nothing for the operator.
            settings: LoadedSettings::default(),
        };
        runtime.spawn(async move {
            serve(options, move |address| tx.send(address).unwrap())
                .await
                .unwrap();
        });
        let address = rx.recv_timeout(Duration::from_secs(60)).unwrap();
        Self {
            address,
            folder,
            _runtime: runtime,
        }
    }

    /// The base project with a Face and a Pocket, built through the wire,
    /// saved and opened again.
    fn with_a_job() -> Self {
        let server = Self::start(Some(base_project()));
        for operation in ["face", "pocket"] {
            let call = json!({ "args": { "operation_type": operation } });
            let answer = server.tool("add_toolpath_via_gui", &call);
            assert!(answer["applied"]["created"].is_object(), "{answer}");
        }
        let state = server.state();
        assert_eq!(ids(&state).len(), 2, "{state}");
        let pocket = ids(&state)[1];
        let model = state["models"][0]["id"].clone();
        let items = server.tool(
            "list_model_items",
            &json!({ "args": { "model_id": model } }),
        );
        let pick = json!({ "replace": { "rules": [], "picks": [items["items"][0]["key"]] } });
        server.tool(
            "edit_toolpath_selection",
            &json!({ "toolpath_id": pocket, "args": { "edit": pick } }),
        );
        let floor = json!({ "floor": { "from": "top", "depth": 6.0 } });
        server.tool(
            "set_toolpath_floor",
            &json!({ "toolpath_id": pocket, "args": floor }),
        );
        let file = server.folder.path().join("job.toml");
        server.tool("save_project", &json!({ "args": { "path": file } }));
        server.tool("load_project", &json!({ "args": { "path": file } }));
        let state = server.state();
        assert_eq!(ids(&state).len(), 2, "{state}");
        assert_eq!(state["undo"]["can_undo"], false);
        server
    }

    fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Reply {
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(120)))
            .unwrap();
        let mut text = format!("{method} {path} HTTP/1.1\r\nconnection: close\r\n");
        if !headers.iter().any(|(name, _)| *name == "host") {
            text.push_str(&format!("host: {}\r\n", self.address));
        }
        for (name, value) in headers {
            text.push_str(&format!("{name}: {value}\r\n"));
        }
        text.push_str(&format!(
            "content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        ));
        stream.write_all(text.as_bytes()).unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).unwrap();
        let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&raw[..split]).to_lowercase();
        let mut body = raw[split + 4..].to_vec();
        if head.contains("transfer-encoding: chunked") {
            body = unchunk(&body);
        }
        Reply {
            status: head.split(' ').nth(1).unwrap().parse().unwrap(),
            head,
            body,
        }
    }

    fn get(&self, path: &str) -> Reply {
        self.send("GET", path, &[], "")
    }

    fn post(&self, path: &str, body: &Value) -> Reply {
        self.send("POST", path, &[], &body.to_string())
    }

    fn state(&self) -> Value {
        self.get("/api/state").json()
    }

    fn tool(&self, name: &str, call: &Value) -> Value {
        let answer = self.post(&format!("/api/tool/{name}"), call).json();
        assert_eq!(answer["ok"], true, "{name}: {answer}");
        // A tool states a refusal in its own answer.
        assert!(answer["result"]["error"].is_null(), "{name}: {answer}");
        answer["result"].clone()
    }

    fn until(&self, what: &str, test: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let state = self.state();
            if test(&state) {
                return state;
            }
            assert!(
                start.elapsed() < Duration::from_secs(120),
                "{what} did not happen: {state}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The state when no worker and no plan runs.
    fn idle(&self) -> Value {
        self.until("the work ends", |state| {
            state["jobs"]["plan"].is_null()
                && state["jobs"]["lanes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|lane| lane["active"] == false && lane["queued"] == 0)
        })
    }

    /// Generate one toolpath. The load starts an automatic run of its own,
    /// so the state is read when both are done.
    fn generate(&self, id: u64) -> Value {
        self.until("the automatic run starts", |state| {
            state["toolpaths"][0]["state"] != "ready"
        });
        self.idle();
        self.tool("generate_toolpath", &json!({ "toolpath_id": id }));
        self.idle()
    }

    fn feed(&self, id: u64) -> Value {
        let params = self.tool("get_toolpath_params", &json!({ "toolpath_id": id }));
        params["operation"]["params"]["feed_rate"].clone()
    }
}

fn unchunk(mut raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(line) = raw.windows(2).position(|w| w == b"\r\n") {
        let size = usize::from_str_radix(std::str::from_utf8(&raw[..line]).unwrap(), 16).unwrap();
        if size == 0 {
            break;
        }
        let start = line + 2;
        out.extend(&raw[start..start + size]);
        raw = &raw[start + size + 2..];
    }
    out
}

/// The header of a binary answer, with a check of each array range.
fn bulk(reply: &Reply) -> Value {
    assert_eq!(reply.status, 200);
    let word = |at: usize| u32::from_le_bytes(reply.body[at..at + 4].try_into().unwrap());
    assert_eq!(&reply.body[..4], b"RSC1");
    let base = 8 + word(4) as usize;
    let head: Value = serde_json::from_slice(&reply.body[8..base]).unwrap();
    for (name, array) in head["arrays"].as_object().unwrap() {
        let size = if array["type"] == "u8" { 1 } else { 4 };
        let start = base + array["offset"].as_u64().unwrap() as usize;
        let end = start + array["len"].as_u64().unwrap() as usize * size;
        assert_eq!(start % 4, 0, "{name} is aligned");
        assert!(end <= reply.body.len(), "{name} is inside the answer");
    }
    head
}

fn ids(state: &Value) -> Vec<u64> {
    state["toolpaths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_u64().unwrap())
        .collect()
}

fn labels(state: &Value) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    state["undo"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| (text(&step["author"]), text(&step["label"])))
        .collect()
}

#[test]
fn the_page_and_the_state_are_for_this_machine_only() {
    let server = Server::with_a_job();
    let state = server.state();
    assert_eq!(state["project"]["dirty"], false);
    assert!(!ids(&state).is_empty());
    assert_eq!(server.get("/").body, b"<p>page</p>");
    assert_eq!(server.get("/../secret").status, 404);
    assert_eq!(server.get("/%2e%2e/secret").status, 404);
    assert_eq!(server.get("/api/tool/none").status, 405);
    let other_site = [("origin", "http://example.com")];
    assert_eq!(
        server.send("POST", "/api/undo", &other_site, "{}").status,
        403
    );
    assert_eq!(server.send("POST", "/mcp", &other_site, "{}").status, 403);
    // A name of another site that points at this machine (DNS rebinding).
    let other_name = [("host", "example.com:8770")];
    assert_eq!(
        server.send("GET", "/api/state", &other_name, "").status,
        403
    );
    let dev_page = [("origin", "http://localhost:5173")];
    assert_eq!(server.send("GET", "/api/state", &dev_page, "").status, 200);
    let schema = server.get("/api/schema").json();
    for key in state.as_object().unwrap().keys() {
        assert!(schema["properties"][key].is_object(), "{key} has a type");
    }
}

#[test]
fn a_job_generates_simulates_plays_and_exports() {
    let server = Server::with_a_job();
    let state = server.state();
    let last = *ids(&state).last().unwrap();
    server.tool("generate_all", &json!({}));
    server.tool("run_simulation", &json!({}));
    let state = server.state();
    assert!(
        state["toolpaths"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["state"] == "done" && row["result_key"].is_string()),
        "{state}"
    );
    assert_eq!(state["sim"]["status"], "current");
    let moves = state["sim"]["total_moves"].as_u64().unwrap();
    assert!(moves > 0);

    let path = bulk(&server.get(&format!("/api/bulk/path/{last}")));
    let vertices = path["arrays"]["move"]["len"].as_u64().unwrap();
    assert!(vertices > 0);
    assert_eq!(path["arrays"]["position"]["len"], vertices * 3);
    let time = bulk(&server.get("/api/bulk/time"));
    assert_eq!(time["arrays"]["seconds"]["len"], moves);
    let run = server.get("/api/sim/run").json();
    assert_eq!(run["spans"].as_array().unwrap().len(), ids(&state).len());
    let total = run["total_s"].as_f64().unwrap();
    let shown = state["sim"]["total_s"].as_f64().unwrap();
    assert!((total - shown).abs() < 1e-6 * shown, "{total} {shown}");
    bulk(&server.get("/api/bulk/stock/start?setup=0"));
    bulk(&server.get("/api/bulk/stock/final?setup=0"));
    bulk(&server.get(&format!("/api/bulk/stock/after/{last}")));

    let load = server.get(&format!("/api/bulk/load/{last}?buckets=200"));
    assert_eq!(load.status, 200);
    let load = bulk(&load);
    let (meta, arrays) = (&load["meta"], &load["arrays"]);
    for name in ["s", "move", "chip", "power"] {
        assert_eq!(arrays[name]["len"], 200, "{name}: {arrays}");
    }
    let bars = arrays["chip_time"]["len"].as_u64().unwrap();
    assert_eq!(arrays["chip_edge"]["len"], bars + 1);
    let cells = meta["nx"].as_u64().unwrap() * meta["ny"].as_u64().unwrap();
    assert_eq!(arrays["heat"]["len"], cells);
    // The peak is the one of the load report that the agent reads.
    let report = server.tool("get_tool_load_report", &json!({}));
    let peak = meta["metrics"]["chip"]["peak"].as_f64().unwrap();
    assert!(peak > 0.0, "{meta}");
    let row = report["load_report"]["per_toolpath"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["toolpath_id"] == last)
        .unwrap();
    let seen = row["chipload"]["approach_to_max"]["observed_mm_per_tooth"]
        .as_f64()
        .unwrap();
    assert!((peak - seen).abs() < 1e-6, "{peak} {seen}");
    assert_eq!(server.get("/api/bulk/load/999?buckets=9").status, 404);

    // Back, forward, and the end.
    for to in [moves / 2, moves / 4, moves / 3, moves] {
        let start = Instant::now();
        let shown = loop {
            let shown = bulk(&server.post("/api/playback", &json!({ "move": to })));
            if shown["meta"]["waiting"] == false {
                break shown;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "move {to}");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(shown["meta"]["move"], to);
        assert!(shown["arrays"]["position"]["len"].as_u64().unwrap() > 0);
    }

    let file = server.folder.path().join("job.nc");
    server.tool("export_gcode", &json!({ "args": { "path": file } }));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.lines().count() > 20, "{text}");
    export_page(&server, &text);
}

/// The Readiness page: it shows the bytes that the tool writes, and its
/// save writes the bytes that it shows.
fn export_page(server: &Server, from_the_tool: &str) {
    let view = server.get("/api/export").json();
    assert_eq!(view["layout"], "one");
    assert_eq!(view["error"], Value::Null);
    assert_eq!(view["files"].as_array().unwrap().len(), 1);
    let key = view["key"].as_str().unwrap().to_owned();
    let shown = server.get(&format!("/api/export/text/0?key={key}"));
    assert_eq!(shown.status, 200);
    assert_eq!(shown.body, from_the_tool.as_bytes());
    let lines = from_the_tool.lines().count();
    assert_eq!(view["files"][0]["lines"], lines);

    let save = |key: &str, replace: bool| {
        let folder = server.folder.path();
        let body = json!({ "key": key, "folder": folder, "replace": replace });
        server.post("/api/export/save", &body)
    };
    let written = save(&key, false).json();
    assert_eq!(written["outcome"], "written", "{written}");
    let path = written["paths"][0].as_str().unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), from_the_tool);
    assert_eq!(save(&key, false).json()["outcome"], "exists");
    assert_eq!(save(&key, true).json()["outcome"], "written");

    // One file for each toolpath, and a name that is a path.
    let mut options = view["options"].clone();
    options["layout"] = json!("toolpath");
    let view = server.post("/api/export", &options).json();
    let names: Vec<_> = view["files"].as_array().unwrap().iter().collect();
    assert_eq!(names.len(), 2);
    assert_ne!(names[0]["name"], names[1]["name"]);
    options["name"] = json!("../job.nc");
    assert_eq!(server.post("/api/export", &options).status, 409);

    // The old program is gone, so its key saves nothing.
    assert_eq!(save(&key, true).status, 409);
    let old = server.get(&format!("/api/export/text/0?key={key}"));
    assert_eq!(old.status, 409);

    // The controller is project data: it is one undo step.
    let edit = json!({ "edit": "post", "format": "linuxcnc" });
    assert_eq!(server.post("/api/edit", &edit).status, 200);
    let view = server.get("/api/export").json();
    assert_eq!(view["project"]["post"], "linuxcnc");
    assert_eq!(server.post("/api/undo", &json!({})).status, 200);
    let view = server.get("/api/export").json();
    assert_eq!(view["project"]["post"], "grbl");
}

/// Row 34, stage 2: the page reads the thin wood from the triage of
/// `get_diagnostics`. A cell too wide to show such wood is a note.
#[test]
fn the_page_reads_that_thin_wood_was_not_measured_row34() {
    let server = Server::with_a_job();
    server.tool("generate_all", &json!({}));
    server.tool("run_simulation", &json!({ "args": { "resolution": 1.0 } }));
    let triage = server.tool("get_diagnostics", &json!({}))["triage"].clone();
    let is_thin_wood = |row: &&Value| {
        row["diagnostic"]["id"] == rs_cam_core::diagnostics::ids::PROJECT_THIN_WOOD_STAYS
    };
    let notes: Vec<&Value> = triage["advisories"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(is_thin_wood)
        .collect();
    assert_eq!(notes.len(), 1, "one note for the one setup: {triage}");
    let note = &notes[0]["diagnostic"];
    assert_eq!(note["scope"]["kind"], "setup");
    assert!(
        note["message"].as_str().unwrap().contains("NOT MEASURED"),
        "{note}"
    );
    for list in ["safety", "actions"] {
        assert!(
            !triage[list]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| is_thin_wood(&r))
        );
    }
}

#[test]
fn undo_covers_the_person_and_the_agent() {
    let server = Server::with_a_job();
    let id = ids(&server.state())[0];
    let before = server.generate(id);
    let key = before["toolpaths"][0]["result_key"].clone();
    assert!(key.is_string());
    let feed = server.feed(id);

    // A drag: two writes with one gesture name are one step.
    for value in [610.0, 620.0] {
        server.tool(
            "set_toolpath_param",
            &json!({
                "toolpath_id": id,
                "gesture": "drag-1",
                "args": { "param": "feed_rate", "value": value },
            }),
        );
    }
    let state = server.state();
    let steps = labels(&state);
    assert_eq!(steps.len(), 1, "{steps:?}");
    assert_eq!(steps[0].0, "user");
    assert!(steps[0].1.contains("620"), "{steps:?}");
    assert_eq!(state["undo"]["steps"][0]["toolpath_id"], id);

    // A request with no notice text still names its step.
    server.tool(
        "set_toolpath_enabled",
        &json!({ "toolpath_id": id, "args": { "enabled": false } }),
    );
    let steps = labels(&server.state());
    assert!(steps[1].1.starts_with("Turn '"), "{steps:?}");
    assert!(steps[1].1.ends_with("' off"), "{steps:?}");
    server.send("POST", "/api/undo", &[], "{}");
    assert_eq!(labels(&server.state()).len(), 1);

    // The agent writes through its own door.
    let head = [("accept", "application/json, text/event-stream")];
    let hello = server.send(
        "POST",
        "/mcp",
        &head,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": { "name": "test", "version": "1" } } })
        .to_string(),
    );
    assert_eq!(hello.status, 200, "{}", hello.head);
    let session = hello
        .head
        .lines()
        .find_map(|line| line.strip_prefix("mcp-session-id: "))
        .unwrap()
        .to_owned();
    let head = [head[0], ("mcp-session-id", session.as_str())];
    let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    server.send("POST", "/mcp", &head, &ready.to_string());
    let call = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
        "name": "set_toolpath_param",
        "arguments": { "index": 0, "param": "feed_rate", "value": 700.0 } } });
    let answer = server.send("POST", "/mcp", &head, &call.to_string());
    assert_eq!(answer.status, 200, "{}", answer.head);
    let steps = labels(&server.state());
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert_eq!(steps[1].0, "ai");
    assert_eq!(server.feed(id), 700.0);

    assert_eq!(server.post("/api/undo", &json!({})).status, 200);
    assert_eq!(server.feed(id), 620.0);
    assert_eq!(server.post("/api/undo", &json!({})).status, 200);
    assert_eq!(server.feed(id), feed);
    let state = server.state();
    assert_eq!(state["toolpaths"][0]["state"], "done");
    assert_eq!(state["toolpaths"][0]["result_key"], key, "the path is back");
    assert_eq!(server.post("/api/undo", &json!({})).status, 409);
    assert_eq!(server.post("/api/redo", &json!({})).status, 200);
    assert_eq!(server.feed(id), 620.0);
    // A read makes no step, and a new edit ends the redo.
    server.tool("list_toolpaths", &json!({}));
    assert_eq!(server.state()["undo"]["can_redo"], true);
    let rename = json!({ "edit": "rename_toolpath", "id": id, "name": "Mine" });
    assert_eq!(server.post("/api/edit", &rename).status, 200);
    assert_eq!(server.state()["undo"]["can_redo"], false);
}

#[test]
fn undo_puts_back_what_an_edit_removed_with_its_ids() {
    let server = Server::with_a_job();
    let before = server.state();
    let first = ids(&before);
    let id = first[0];
    let edit = |body: Value| {
        let reply = server.post("/api/edit", &body);
        assert_eq!(reply.status, 200, "{body}: {}", reply.json());
        server.state()
    };
    let state = edit(json!({ "edit": "duplicate_toolpath", "id": id }));
    let copy = *ids(&state).iter().find(|id| !first.contains(id)).unwrap();
    server.post("/api/undo", &json!({}));
    assert_eq!(ids(&server.state()), first);
    // The next id is new: a page can still hold a key of the old one.
    let state = edit(json!({ "edit": "duplicate_toolpath", "id": id }));
    assert!(!ids(&state).contains(&copy), "{:?}", ids(&state));

    let tool = before["tools"][0]["id"].clone();
    let state = edit(json!({ "edit": "duplicate_tool", "id": tool }));
    let tools = |state: &Value| state["tools"].as_array().unwrap().len();
    assert_eq!(tools(&state), tools(&before) + 1);
    let state = edit(json!({ "edit": "rename_setup", "id": 0, "name": "Top side" }));
    assert_eq!(state["setups"][0]["name"], "Top side");
    edit(json!({ "edit": "setup_pause_message", "id": 0, "message": "Turn the part" }));
    edit(json!({ "edit": "setup_datum", "id": 0, "xy": "corner_br", "z": "table", "notes": "" }));
    let model = before["models"][0]["id"].clone();
    edit(json!({ "edit": "setup_models", "id": 0, "models": [model] }));
    let steps = server.state()["undo"]["steps"].as_array().unwrap().len();
    for _ in 0..steps {
        assert_eq!(server.post("/api/undo", &json!({})).status, 200);
    }
    let state = server.state();
    assert_eq!(state["setups"], before["setups"]);
    assert_eq!(state["tools"], before["tools"]);
    assert_eq!(ids(&state), first);

    let refused = server.post(
        "/api/edit",
        &json!({ "edit": "rename_setup", "id": 99, "name": "x" }),
    );
    assert_eq!(refused.status, 409);
    let refused = server.post(
        "/api/edit",
        &json!({ "edit": "setup_datum", "id": 0, "xy": "here", "z": "table", "notes": "" }),
    );
    assert_eq!(refused.status, 409);
    assert_eq!(server.state()["undo"]["can_undo"], false);
}

#[test]
fn an_undo_stops_the_run_and_keeps_the_restored_path() {
    let server = Server::with_a_job();
    let id = ids(&server.state())[0];
    let key = server.generate(id)["toolpaths"][0]["result_key"].clone();
    let write = json!({ "toolpath_id": id, "args": { "param": "stepover", "value": 3.0 } });
    server.tool("set_toolpath_param", &write);
    let run = server.post(
        "/api/tool/generate_toolpath",
        &json!({ "toolpath_id": id, "detach": true }),
    );
    assert_eq!(run.status, 202);
    // The detached call is in the lane, or it is done, before the undo.
    server.until("the run starts", |state| {
        state["toolpaths"][0]["state"] != "out_of_date"
    });
    assert_eq!(server.post("/api/undo", &json!({})).status, 200);
    let state = server.idle();
    assert_eq!(state["toolpaths"][0]["state"], "done", "{state}");
    assert_eq!(state["toolpaths"][0]["result_key"], key);
}

#[test]
fn a_project_opens_saves_and_starts_with_no_history() {
    let server = Server::with_a_job();
    let job = server.folder.path().join("job.toml");
    assert_eq!(server.post("/api/project/new", &json!({})).status, 200);
    assert_eq!(server.state()["project"]["path"], Value::Null);
    server.tool("add_setup", &json!({ "args": { "name": "Two" } }));
    let state = server.state();
    assert_eq!(state["project"]["dirty"], true);
    assert_eq!(state["undo"]["can_undo"], true);
    assert_eq!(server.post("/api/project/new", &json!({})).status, 409);
    let open = json!({ "args": { "path": job, "discard_unsaved": true } });
    server.tool("load_project", &open);
    let state = server.state();
    assert_eq!(state["undo"]["can_undo"], false);
    assert_eq!(state["undo"]["steps"], json!([]));

    let file = server.folder.path().join("copy.toml");
    let rename = json!({ "edit": "rename_toolpath", "id": ids(&state)[0], "name": "Mine" });
    assert_eq!(server.post("/api/edit", &rename).status, 200);
    server.tool("save_project", &json!({ "args": { "path": file } }));
    assert_eq!(server.state()["project"]["dirty"], false);
    let listing = server
        .get(&format!(
            "/api/files?kind=project&dir={}",
            server.folder.path().display()
        ))
        .json();
    let names: Vec<&Value> = listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| &entry["name"])
        .collect();
    assert_eq!(
        names,
        ["page", "copy.toml", "job.toml"],
        "folders first, no other file"
    );
    assert_eq!(server.post("/api/project/new", &json!({})).status, 200);
    assert_eq!(ids(&server.state()), Vec::<u64>::new());
    server.tool("load_project", &json!({ "args": { "path": file } }));
    assert_eq!(server.state()["toolpaths"][0]["name"], "Mine");
}

/// The doors of the Setup page and of the Linking and Heights tabs, and the
/// edits that only they use.
#[test]
fn the_page_reads_and_writes_the_setup_and_the_linking_values() {
    let server = Server::with_a_job();
    let state = server.state();
    let pocket = ids(&state)[1];

    let detail = server.get(&format!("/api/toolpath/{pocket}"));
    assert_eq!(detail.status, 200);
    let detail = detail.json();
    assert!(detail["stock_bottom_z"].is_number(), "{detail}");
    assert_eq!(detail["heights_set"], json!([]));
    let field = |detail: &Value, name: &str| {
        detail["dressups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(field(&detail, "arc_fitting")["type"], "bool");
    assert_eq!(field(&detail, "arc_tolerance")["owner"], "arc_fitting");
    assert_eq!(field(&detail, "dogbone_angle")["range"]["max"], 135.0);
    // Each name in the list is one that the tool takes, with its own value.
    for f in detail["dressups"].as_array().unwrap() {
        if f["owner"].is_null() {
            let set = json!({ "key": f["name"], "value": f["value"] });
            let answer = server.post(
                "/api/tool/set_dressup_field",
                &json!({ "toolpath_id": pocket, "args": set }),
            );
            assert_eq!(answer.json()["ok"], true, "{f}: {}", answer.json());
        }
    }
    let on = json!({ "key": "dogbone", "value": true });
    server.tool(
        "set_dressup_field",
        &json!({ "toolpath_id": pocket, "args": on }),
    );
    let detail = server.get(&format!("/api/toolpath/{pocket}")).json();
    assert_eq!(field(&detail, "dogbone")["value"], true);
    assert!(field(&detail, "dogbone_angle")["value"].is_number());
    assert_eq!(server.get("/api/toolpath/999").status, 404);

    let setup = state["setups"][0]["id"].clone();
    let detail = server.get(&format!("/api/setup/{setup}"));
    assert_eq!(detail.status, 200);
    assert!(
        detail.json()["datum"]["xy"].is_string(),
        "{}",
        detail.json()
    );
    assert_eq!(server.get("/api/setup/999").status, 404);
    let tool = state["tools"][0]["id"].clone();
    let tool = server.get(&format!("/api/project-tool/{tool}")).json();
    assert!(tool["diameter"].is_number(), "{tool}");
    assert!(tool.get("centre_cutting").is_some(), "{tool}");
    for list in ["/api/materials", "/api/machine-presets"] {
        let rows = server.get(list).json();
        assert!(!rows.as_array().unwrap().is_empty(), "{list}");
    }

    let post = json!({ "edit": "post", "spindle_rpm": 12000 });
    assert_eq!(server.post("/api/edit", &post).status, 200);
    assert_eq!(server.get("/api/output").json()["spindle_rpm"], 12000);
    let edit = |body: Value| server.post("/api/edit", &body);
    let id = state["tools"][0]["id"].clone();
    let change =
        json!({ "edit": "tool", "id": id, "name": "Mine", "number": 7, "tool_type": "v_bit" });
    assert_eq!(edit(change).status, 200);
    let tool = server.state()["tools"][0].clone();
    assert_eq!(
        (&tool["name"], &tool["number"], &tool["kind"]),
        (&json!("Mine"), &json!(7), &json!("v_bit"))
    );
    assert!(edit(json!({ "edit": "tool", "id": id, "name": " " })).status >= 400);
    assert_eq!(server.post("/api/undo", &json!({})).status, 200);
    assert_eq!(server.state()["tools"][0], state["tools"][0]);
    let limits = |feed: f64| json!({ "edit": "machine_limits", "max_feed_mm_min": feed });
    assert_eq!(edit(limits(4321.0)).status, 200);
    assert!(edit(limits(0.0)).status >= 400);

    // A library name never leaves the library folder.
    let tool = state["tools"][0]["id"].clone();
    for name in ["", "../up", ".hidden", "a/b"] {
        let save = json!({ "edit": "save_tool", "id": tool, "catalog": name });
        let answer = server.post("/api/edit", &save);
        assert!(answer.status >= 400, "{name}: {}", answer.json());
    }
}
