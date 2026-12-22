# web/ — the browser host (feature `web`)

The bin `rs_cam_web` (`src/bin/web.rs`) runs the application with no window.
It serves the page of `/web` and the MCP server from one process. The
person and the agent edit one `ProjectSession`. The wire contract is
`planning/web_ui_build_2026-12-23/API.md`.

## File map

| File | What it holds |
|---|---|
| `host.rs` | The host thread, which owns the `RsCamApp`. `Host::call` runs a closure between two passes. `host_pass` is the frame loop without a frame |
| `server.rs` | The axum routes, the event stream, `/mcp`, and the check of `Host` and `Origin` |
| `views.rs` | The state snapshot: types and builders |
| `edits.rs` | `POST /api/edit`: the edits that no MCP tool has |
| `undo.rs` | `HostUndo`: one step for each command, with its author |
| `times.rs` | `CycleTimes`: the cached times of each toolpath and of the run |
| `bulk.rs` | Binary data: meshes, drawings, paths, stock, time lines, playback |
| `load.rs` | The load charts of a toolpath, from the memo of the desktop charts |
| `detail.rs` | `GET /api/toolpath/{id}`: linking fields with their ranges, heights that are set |
| `setup.rs` | The reads of the Setup page, and `POST /api/finish-plan` |
| `export.rs` | The export: text, files, run book, setup sheet. No finding refuses it |

`controller/web_host.rs` holds the controller half of an undo.

## Invariants

- The page calls the same MCP router as an agent (`/api/tool/{name}`). Add
  a tool or an `edits.rs` row. Do not write to the session from a route.
- An answered write is visible in the next `GET /api/state`: the snapshot is
  built on the host thread, not read from the last event.
- `RequestAuthor` names who made a change. A page call is `User`, a `/mcp`
  call is `Ai`.
- An undo restores the project, the results and the view runtime together,
  and first stops the work in flight. An answer of an older revision never
  replaces a restored result (`controller/events/compute.rs`).
- The server binds to loopback only. A foreign `Origin` or `Host` gets 403,
  because each page in the browser can reach this port.
- Nothing slow runs on the host thread for a state read. The scan of the cut
  trace is in the `times.rs` cache.

## Traps

- `ctx.request_repaint` does not wake the host. Send through a tool server
  of `Host::tool_server`, which holds a waker.
- `screenshot_gui` and `ui_input` need a window. They refuse here.
- A load starts the automatic generation 500 ms later. A test waits for idle
  before it reads a `result_key`.
- `ProjectSnapshot::of` names each session field. A new field of
  `ProjectSession` does not compile until the undo carries it.

## Sentries

- `web::` (wire tests and unit tests): run with `--features web --lib web::`.
- `npm --prefix web run check`: the page in Chrome against the `release-fast` bin.
- `controller::tests::generate_all::an_answer_after_an_undo_does_not_replace_the_restored_path`.
- `rs_cam_core` `--lib undo_snapshot`.
