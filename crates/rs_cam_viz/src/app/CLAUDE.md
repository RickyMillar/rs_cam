# `app/` — the application shell and the embedded MCP server

The egui application, its per-frame work and the GUI-side MCP requests. The server lives here, not in `rs_cam_mcp`.

## Files

- `../app.rs`: `RsCamApp` and the frame loop.
- `mcp.rs` + `mcp/`: the MCP pump (`handle_mcp_request`); `commands.rs` (core route); `commands/` (`stock_changes.rs`, `selection.rs`, `import.rs`, `drawing.rs`, `dressups.rs`, `floor.rs`, `obstacles.rs`, each with its GUI parity tests); `project.rs` (`list_toolpaths` = `mcp_bridge::build_list_toolpaths_response`), `generation.rs`, `diagnostics.rs`, `simulation.rs`, `view.rs` (screenshots, `set_ui_view`, `ui_input`).
- `synthetic_input.rs`: the `ui_input` sequencer; `raw_input_hook` feeds it.
- `export.rs`: the GUI export path. `simulation.rs`: per-frame simulation work. `input.rs`: keys via `actions::dispatch_workspace_keys`. `file_dialog.rs`: every `rfd` dialog, off the frame, one at a time (`AfterPick`).
- `viewport.rs`, `gpu_upload.rs` + `gpu_upload/` (a file per slot; key and build read one `SlotInputs`; `face_state.rs`, `model_edges.rs`, `wireframe.rs`), `pin_marks.rs`, `obstacle_marks.rs`: the frame and the upload.

## Viewport traps

- The drawing uploads on a change of the report `Arc` (`ReportDetector`), never per frame. A drawing that no drawn toolpath reads uploads as `neutral_drawing_vertices`.
- A hidden model (`ModelVisibility`) uploads no mesh and no drawing; every pick reads `PickContext::visibility`.
- Click order: the view cube (`face_at`, `on_cube`), the tab editor (also the right-click and a drag that starts on a tab), pick mode, the drawing popover, the plain pick. `drag_anchor` gives the orbit pivot.
- Pick mode: `pick_bar::click_event` maps a click; a box is `handle_box_release` → `picking::visible_keys` → `gesture_events(BoxRelease)`; Escape cancels the box first. `InputEnv.scheme` reads `app_settings.display.mouse_scheme` each frame.
- `hover_result` picks once per frame; every hover reader reads it. One `HoverTarget` by `selection_highlight::hover_target`; a click goes through `interaction::intent::gesture_events`. The hover ring (`upload_hover_lines`) and tab marks (`upload_tab_lines`) are their own buffers. A hover builds no mesh: `face_state.rs` writes the STEP face state words after `meshes::upload`. `wireframe.rs` runs in the Wireframe display mode only.
- `set_ui_view` `camera` calls `state::camera::apply_camera_request` (checked first); the view fields write `SimulationState` / `PanelState`.

## Invariants

- The frame maps no stock: a scrub reset asks the analysis lane (`step_live_stock`, `request_scrub_stock`); `scrub_tests.rs`.
- An MCP mutation dispatches through the UI command path. `add_toolpath` drafts with core `draft_toolpath` and replies `unset` (`every_add_door_takes_one_model_and_tool_q7`).
- A setter stales the result. Regenerate before you export. Tool and model rebinding uses its own endpoint, not a generic setter.
- Export refuses no finding and takes no override. It leaves out an enabled op with no current result and names it (`export.op_left_out`). An MCP export takes `io::export`'s reporting door; do not re-run the validator. Each written file gets its run book (`io::export::write_run_book`).
- Use `generation_status` and `cancel_generation` for a long job; do not queue a second one. Capture an MCP screenshot after the frame applied the view; it is not a core test.
- Read `mcp/CLAUDE.md` before you change the pump, the `mcp-server` thread or the winit host exit.

## Sentries

`cargo test -p rs_cam_viz -q --test <name>`: `mcp_authoring_surface`, `mcp_core_arm_describes_every_row`, `mcp_escape_hatches`, `mcp_wire_surface_pin`, `export_parity_core_vs_gui_p0`, `a_click_picks_the_drawn_item_p2_6`, `file_dialogs_run_off_the_frame_f218`. Lib: `mcp_and_gui_give_one_open_sides_pocket_opensides`, `three_doors_give_one_max_depth_toolpath_g_maxdepth`.

History and reasons: `planning/folder_notes/rs_cam_viz__app.md`.
