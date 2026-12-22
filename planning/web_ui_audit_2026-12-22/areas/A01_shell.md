## Summary

The shell is one eframe application with its own winit event loop.
It has a menu bar, four workspace tabs, a status bar, a shortcut layer, seven modal or window surfaces, toasts and native file dialogs.

Surprises:

1. One table (`ui/actions.rs`, `ACTIONS`) holds every menu row, key, scope, enabled rule and refusal text.
2. Events apply after the draw (`app.rs:1432`). The frame loop is also the driver of compute drains, MCP, auto-regenerate and GPU upload.
3. An off-frame pump (`host.rs:294`) does the same work without a paint, because a hidden Wayland surface gets no frame.
4. Undo covers edits of stock, post, tool, toolpath parameter, machine, obstacle, head and shoe, model drawing edits, and one add (a bore from a drill). Other adds, and remove, duplicate, enable and import, have no undo. (Lead correction, 2026-12-22: the first text omitted `BoreAdded` and `ModelDrawingEdits`.)
5. The settings file (`~/.config/rs_cam/settings.toml`) holds view values and behaviour values together.
6. The unsaved guard and Preferences are `egui::Window`, not `egui::Modal`. They do not block input behind them [I].

## Rows

```jsonl
{"t": "surface", "id": "shell.window", "name": "Main window and frame loop", "kind": "panel", "opens_from": "process start (rs_cam_gui)", "purpose": "Own the OS window, run the frame, route input", "states": ["idle", "busy", "minimised", "mcp mode"], "size": "S", "src": ["lib.rs:48", "app.rs:1127", "host.rs:294"]}
{"t": "surface", "id": "shell.menu", "name": "Menu bar", "kind": "menu", "opens_from": "always drawn at the top", "purpose": "Run file, edit, toolpath, tools, workspace, simulation, view and help actions", "states": ["row disabled with a reason"], "size": "L", "src": ["ui/menu_bar.rs:9", "ui/actions.rs:259"]}
{"t": "surface", "id": "shell.shortcuts_keys", "name": "Keyboard shortcut layer", "kind": "menu", "opens_from": "key press", "purpose": "Run the same actions by key", "states": ["inactive while a text field has focus", "owned by the trace modal in Simulation"], "size": "L", "src": ["ui/actions.rs:1316", "app/input.rs:445", "app/input.rs:581"]}
{"t": "surface", "id": "shell.workspace_bar", "name": "Workspace tabs and job progress", "kind": "panel", "opens_from": "always drawn under the menu", "purpose": "Switch workspace; show and cancel a job run", "states": ["tab dot", "job running", "cancel requested"], "size": "S", "src": ["ui/workspace_bar.rs:24"]}
{"t": "surface", "id": "shell.status_bar", "name": "Status bar", "kind": "panel", "opens_from": "bottom of Setup and Readiness layouts", "purpose": "Show counts, verdict, lanes, warnings, modified", "states": ["lane busy", "warnings", "modified", "SIM"], "size": "S", "src": ["ui/status_bar.rs:42", "app.rs:610"]}
{"t": "surface", "id": "shell.layout.setup", "name": "Setup layout", "kind": "panel", "opens_from": "Setup tab", "purpose": "Place setup tree, inspector, status bar and viewport", "states": ["status message"], "size": "S", "src": ["app.rs:610"]}
{"t": "surface", "id": "shell.layout.toolpaths", "name": "Toolpaths layout", "kind": "panel", "opens_from": "Toolpaths tab", "purpose": "Place toolpath panels and viewport", "states": [], "size": "S", "src": ["app.rs:725"]}
{"t": "surface", "id": "shell.layout.simulation", "name": "Simulation layout", "kind": "panel", "opens_from": "Simulation tab", "purpose": "Place transport, operation list, diagnostics and viewport", "states": ["preview quality notice"], "size": "S", "src": ["app.rs:818"]}
{"t": "surface", "id": "shell.layout.readiness", "name": "Readiness layout", "kind": "panel", "opens_from": "Readiness tab", "purpose": "Centre the readiness panel; no viewport", "states": [], "size": "S", "src": ["app.rs:676"]}
{"t": "surface", "id": "shell.shortcuts_window", "name": "Keyboard Shortcuts window", "kind": "modal", "opens_from": "Help menu", "purpose": "List keys and mouse gestures for the mouse scheme", "states": ["open"], "size": "S", "src": ["ui/shortcuts_window.rs:179"]}
{"t": "surface", "id": "shell.unsaved_guard", "name": "Unsaved Changes window", "kind": "modal", "opens_from": "Quit, OS close, Open, New, Open recent with a dirty project", "purpose": "Save, discard or cancel before the project is replaced or closed", "states": ["buttons disabled while the file dialog is open"], "size": "S", "src": ["app/export.rs:491", "app.rs:74"]}
{"t": "surface", "id": "shell.load_warnings", "name": "Load warnings modal", "kind": "modal", "opens_from": "load with warnings; status bar warnings count", "purpose": "List what the loader could not do", "states": ["open", "empty"], "size": "S", "src": ["app.rs:1486", "controller.rs:719"]}
{"t": "surface", "id": "shell.load_refusal", "name": "Project not opened modal", "kind": "modal", "opens_from": "an interactive open that core refuses", "purpose": "Show why, list retired keys with fixes, copy text", "states": ["retired keys list", "single error"], "size": "S", "src": ["ui/load_refusal_modal.rs:93", "controller.rs:734"]}
{"t": "surface", "id": "shell.plan_resolution", "name": "Simulation resolution modal", "kind": "modal", "opens_from": "controller pending_plan_confirm during a generate plan", "purpose": "Ask to use a finer cell or cancel the plan", "states": ["open"], "size": "S", "src": ["ui/generation_resolution_modal.rs:24", "controller.rs:447"]}
{"t": "surface", "id": "shell.toasts", "name": "Toast stack", "kind": "notice", "opens_from": "push_notification or push_error", "purpose": "Show info, warning and error messages at the bottom right", "states": ["info", "warning", "error", "max 4 visible; errors always render"], "size": "S", "src": ["app.rs:1527", "controller.rs:89"]}
{"t": "surface", "id": "shell.status_message", "name": "Status line message", "kind": "notice", "opens_from": "set_status (machine library acts)", "purpose": "Show one short text for 5 s", "states": ["expired"], "size": "S", "src": ["controller.rs:826", "controller/events/model.rs:193", "app.rs:610"]}
{"t": "surface", "id": "shell.preferences", "name": "Preferences window", "kind": "modal", "opens_from": "File > Preferences", "purpose": "Edit the settings file", "states": ["draft", "parse error", "restart needed", "read-only Automation"], "size": "L", "src": ["ui/preferences.rs:541", "controller/events/preferences.rs:42"]}
{"t": "surface", "id": "shell.file_dialog", "name": "Native file dialogs", "kind": "modal", "opens_from": "File menu, export wizard, inspector, GRBL panel", "purpose": "Pick or save a local file or folder", "states": ["one at a time", "second request ignored"], "size": "S", "src": ["app/file_dialog.rs:226", "app/file_dialog.rs:311"]}
{"t": "act", "surface": "shell.menu", "label": "File > New project", "input": "menu", "writes": "AppEvent::NewProject -> local:install_project(ProjectSession::new_empty)", "undo": false, "continuous": false, "src": ["ui/actions.rs:261", "controller/io.rs:572"]}
{"t": "act", "surface": "shell.menu", "label": "File > Open project (Ctrl+O)", "input": "menu", "writes": "AppEvent::OpenJob -> file dialog -> ProjectSession::load_with_warnings -> local:install_project", "undo": false, "continuous": false, "src": ["ui/actions.rs:263", "app/input.rs:606", "controller/io.rs:500"]}
{"t": "act", "surface": "shell.menu", "label": "File > Open recent (one row per recent path)", "input": "menu", "writes": "AppEvent::OpenRecentProject -> local:install_project", "undo": false, "continuous": false, "src": ["ui/actions.rs:269", "app.rs:74"]}
{"t": "act", "surface": "shell.menu", "label": "File > Save project (Ctrl+S)", "input": "menu", "writes": "AppEvent::SaveJob -> ProjectSession::save; local:gui.file_path, gui.dirty", "undo": false, "continuous": false, "src": ["ui/actions.rs:271", "controller/io.rs:480"]}
{"t": "act", "surface": "shell.menu", "label": "File > Save project as", "input": "menu", "writes": "AppEvent::SaveProjectAs -> file dialog -> ProjectSession::save", "undo": false, "continuous": false, "src": ["ui/actions.rs:278", "app.rs:102", "controller/io.rs:480"]}
{"t": "act", "surface": "shell.menu", "label": "File > Import", "input": "file", "writes": "setup_panel::import_model_from_disk -> AppEvent::FileDialog -> AppEvent::ImportStl|ImportSvg|ImportDxf|ImportStep", "undo": false, "continuous": false, "src": ["ui/actions.rs:284", "ui/mod.rs:73", "app/file_dialog.rs:311"]}
{"t": "act", "surface": "shell.menu", "label": "File > Export (Ctrl+Shift+E)", "input": "menu", "writes": "UiCommand::OpenExportWizard -> local:show_export_wizard", "undo": false, "continuous": false, "src": ["ui/actions.rs:286", "app/input.rs:404"]}
{"t": "act", "surface": "shell.menu", "label": "File > Direct export > All toolpaths (Ctrl+Alt+E)", "input": "menu", "writes": "UiCommand::ExportGcode -> local:show_preflight", "undo": false, "continuous": false, "src": ["ui/actions.rs:325", "app/input.rs:399"]}
{"t": "act", "surface": "shell.menu", "label": "File > Direct export > Combined with M0 pauses", "input": "menu", "writes": "AppEvent::ExportCombinedGcode -> export_gcode_from_session_reporting -> save dialog", "undo": false, "continuous": false, "src": ["ui/actions.rs:332", "app/input.rs:177"]}
{"t": "act", "surface": "shell.menu", "label": "File > Direct export > one setup (one row per setup)", "input": "menu", "writes": "AppEvent::ExportSetupGcode -> save dialog", "undo": false, "continuous": false, "src": ["ui/actions.rs:338", "app/file_dialog.rs:355"]}
{"t": "act", "surface": "shell.menu", "label": "File > Export setup sheet", "input": "menu", "writes": "AppEvent::ExportSetupSheet -> save dialog (HTML)", "undo": false, "continuous": false, "src": ["ui/actions.rs:300", "app/file_dialog.rs:377"]}
{"t": "act", "surface": "shell.menu", "label": "File > Export SVG preview", "input": "menu", "writes": "AppEvent::ExportSvgPreview -> save dialog", "undo": false, "continuous": false, "src": ["ui/actions.rs:307", "app/export.rs:464"]}
{"t": "act", "surface": "shell.menu", "label": "File > Preferences", "input": "menu", "writes": "AppEvent::OpenPreferences -> local:state.preferences", "undo": false, "continuous": false, "src": ["ui/actions.rs:314", "controller/events/preferences.rs:42"]}
{"t": "act", "surface": "shell.menu", "label": "File > Quit", "input": "menu", "writes": "UiCommand::Quit -> local:unsaved_guard or ViewportCommand::Close", "undo": false, "continuous": false, "src": ["ui/actions.rs:322", "app/input.rs:12"]}
{"t": "act", "surface": "shell.menu", "label": "Edit > Undo (Ctrl+Z)", "input": "menu", "writes": "AppEvent::Undo -> Command::* per UndoAction (SetStockConfig, SetPostConfig, SetMachine, SetMachineHead, SetToolpathShoe, ReplaceTool, RestoreToolpathSnapshot, SetAlignmentPins)", "undo": false, "continuous": false, "src": ["ui/actions.rs:340", "controller/events/mod.rs:727", "controller/events/undo.rs:13"]}
{"t": "act", "surface": "shell.menu", "label": "Edit > Redo (Ctrl+Shift+Z)", "input": "menu", "writes": "AppEvent::Redo -> same Command set", "undo": false, "continuous": false, "src": ["ui/actions.rs:342", "controller/events/undo.rs:92"]}
{"t": "act", "surface": "shell.menu", "label": "Edit > Delete, toolpath focused (Delete, Backspace)", "input": "menu", "writes": "AppEvent::RemoveToolpath -> Command::RemoveToolpath", "undo": false, "continuous": false, "src": ["ui/actions.rs:349", "controller/events/mod.rs:530", "controller/events/toolpath.rs:528"]}
{"t": "act", "surface": "shell.menu", "label": "Edit > Delete, tool focused", "input": "menu", "writes": "AppEvent::RemoveTool -> Command::RemoveTool", "undo": false, "continuous": false, "src": ["ui/actions.rs:349", "controller/events/mod.rs:436", "controller/events/model.rs:277"]}
{"t": "act", "surface": "shell.menu", "label": "Toolpath > Add toolpath (submenu)", "input": "menu", "writes": "AppEvent add events of toolpath_panel::add_menu_items -> Command::AddToolpath", "undo": "unknown", "continuous": false, "src": ["ui/actions.rs:358", "controller/events/toolpath.rs:101"]}
{"t": "act", "surface": "shell.menu", "label": "Toolpath > Generate (G)", "input": "menu", "writes": "AppEvent::GenerateToolpath -> local:start_gui_plan(Ancestors)", "undo": false, "continuous": false, "src": ["ui/actions.rs:365", "controller/events/toolpath.rs:577"]}
{"t": "act", "surface": "shell.menu", "label": "Toolpath > Generate all (Shift+G)", "input": "menu", "writes": "AppEvent::GenerateAll -> local:generation plan", "undo": false, "continuous": false, "src": ["ui/actions.rs:372", "controller/events/mod.rs:550"]}
{"t": "act", "surface": "shell.menu", "label": "Toolpath > Duplicate", "input": "menu", "writes": "AppEvent::DuplicateToolpath -> Command::AddToolpath", "undo": false, "continuous": false, "src": ["ui/actions.rs:379", "controller/events/toolpath.rs:259"]}
{"t": "act", "surface": "shell.menu", "label": "Toolpath > Enabled", "input": "toggle", "writes": "AppEvent::ToggleToolpathEnabled -> Command::SetToolpathEnabled", "undo": false, "continuous": false, "src": ["ui/actions.rs:386", "controller/events/mod.rs:507"]}
{"t": "act", "surface": "shell.menu", "label": "Toolpath > Plan multi-tool finishing", "input": "menu", "writes": "UiCommand::OpenMultitoolPlanner", "undo": "unknown", "continuous": false, "src": ["ui/actions.rs:393", "ui/actions.rs:942"]}
{"t": "act", "surface": "shell.menu", "label": "Tools > Tool library", "input": "menu", "writes": "UiCommand::OpenToolLibrary", "undo": "unknown", "continuous": false, "src": ["ui/actions.rs:402", "ui/actions.rs:942"]}
{"t": "act", "surface": "shell.menu", "label": "Workspace > Setup, Toolpaths, Simulation, Readiness (4 rows)", "input": "menu", "writes": "UiCommand::SwitchWorkspace -> local:state.workspace", "undo": false, "continuous": false, "src": ["ui/actions.rs:410", "app/input.rs:336"]}
{"t": "act", "surface": "shell.menu", "label": "Simulation > Run simulation", "input": "menu", "writes": "AppEvent::RunSimulation -> local:Analysis lane submit", "undo": false, "continuous": false, "src": ["ui/actions.rs:439", "ui/actions.rs:942"]}
{"t": "act", "surface": "shell.menu", "label": "Simulation > Reset simulation", "input": "menu", "writes": "UiCommand::ResetSimulation -> local:state.simulation", "undo": false, "continuous": false, "src": ["ui/actions.rs:446", "controller/events/mod.rs:910", "controller/events/simulation.rs:21"]}
{"t": "act", "surface": "shell.menu", "label": "Simulation > Check holder clearance", "input": "menu", "writes": "AppEvent::RunCollisionCheck -> local:request_collision_check", "undo": false, "continuous": false, "src": ["ui/actions.rs:453", "controller/events/simulation.rs:701"]}
{"t": "act", "surface": "shell.menu", "label": "Simulation > Play/pause (Space)", "input": "toggle", "writes": "UiCommand::ToggleSimPlayback -> local:simulation.playback", "undo": false, "continuous": false, "src": ["ui/actions.rs:460", "controller/events/mod.rs:909"]}
{"t": "act", "surface": "shell.menu", "label": "Simulation > Step back/forward (arrows)", "input": "key", "writes": "UiCommand::SimStepBackward|SimStepForward -> local:playback.current_move", "undo": false, "continuous": true, "src": ["ui/actions.rs:468", "app/input.rs:12"]}
{"t": "act", "surface": "shell.menu", "label": "Simulation > Jump to start/end (Home, End)", "input": "key", "writes": "UiCommand::SimJumpToStart|SimJumpToEnd -> local:playback.current_move", "undo": false, "continuous": false, "src": ["ui/actions.rs:482", "app/input.rs:12"]}
{"t": "act", "surface": "shell.menu", "label": "Simulation > Slower/Faster ([, ])", "input": "key", "writes": "AppEvent::View -> local:playback.speed", "undo": false, "continuous": false, "src": ["ui/actions.rs:496", "ui/actions.rs:1396"]}
{"t": "act", "surface": "shell.menu", "label": "View > Reset view, Fit selection (F), 7 view presets (1-4)", "input": "menu", "writes": "UiCommand::ResetView|FitSelection|SetViewPreset -> local:camera", "undo": false, "continuous": false, "src": ["ui/actions.rs:510", "app/input.rs:12"]}
{"t": "act", "surface": "shell.menu", "label": "View > Show all toolpaths", "input": "toggle", "writes": "UiCommand::ToggleShowAllToolpaths -> local:viewport display", "undo": false, "continuous": false, "src": ["ui/actions.rs:569", "ui/actions.rs:942"]}
{"t": "act", "surface": "shell.menu", "label": "View > Hide/show selected toolpath (H)", "input": "toggle", "writes": "UiCommand::ToggleToolpathVisibility -> local:toolpath visibility", "undo": false, "continuous": false, "src": ["ui/actions.rs:577", "ui/actions.rs:942"]}
{"t": "act", "surface": "shell.menu", "label": "View > Next model colour (,), Next stock colour (.)", "input": "button", "writes": "AppEvent::View -> local:viewport colours", "undo": false, "continuous": false, "src": ["ui/actions.rs:584", "ui/actions.rs:1396"]}
{"t": "act", "surface": "shell.menu", "label": "View > Display overlays (registry rows)", "input": "toggle", "writes": "AppEvent::View(ToggleOverlay) -> local:overlay switches", "undo": false, "continuous": false, "src": ["ui/actions.rs:598", "ui/actions.rs:1396"]}
{"t": "act", "surface": "shell.menu", "label": "Help > Keyboard shortcuts", "input": "menu", "writes": "UiCommand::ShowShortcuts -> local:state.show_shortcuts", "undo": false, "continuous": false, "src": ["ui/actions.rs:601", "app/input.rs:420"]}
{"t": "act", "surface": "shell.shortcuts_keys", "label": "S, P, R, X overlay toggles", "input": "key", "writes": "AppEvent::View(ToggleOverlay) -> local:overlay switches", "undo": false, "continuous": false, "src": ["ui/actions.rs:610", "ui/actions.rs:1396"]}
{"t": "act", "surface": "shell.shortcuts_keys", "label": "Space in Setup/Toolpaths goes to Simulation", "input": "key", "writes": "UiCommand::SwitchWorkspace(Simulation)", "undo": false, "continuous": false, "src": ["ui/actions.rs:638", "ui/actions.rs:942"]}
{"t": "act", "surface": "shell.shortcuts_keys", "label": "F12 screenshot", "input": "key", "writes": "local:screenshot_<unix secs>.png in [paths] screenshots or cwd", "undo": false, "continuous": false, "src": ["ui/actions.rs:645", "app.rs:928"]}
{"t": "act", "surface": "shell.shortcuts_keys", "label": "Escape closes shortcuts window, legend popover or rest confirm, then pick box, then pick mode", "input": "key", "writes": "local:show_shortcuts, overlays, selection_ui; UiCommand::EndViewportMode", "undo": false, "continuous": false, "src": ["app/input.rs:562", "app/input.rs:466"]}
{"t": "act", "surface": "shell.shortcuts_keys", "label": "Tab cycles pick candidates (pick mode)", "input": "key", "writes": "UiCommand::CyclePickCandidate", "undo": false, "continuous": false, "src": ["ui/actions.rs:659", "app/input.rs:445"]}
{"t": "act", "surface": "shell.shortcuts_keys", "label": "Ctrl+A selects all of the chip kinds (pick mode)", "input": "key", "writes": "AppEvent::EditToolpathSelection -> Command::EditSelection", "undo": "unknown", "continuous": false, "src": ["ui/actions.rs:666", "app/input.rs:511", "controller/events/toolpath.rs:204"]}
{"t": "act", "surface": "shell.workspace_bar", "label": "Workspace tab", "input": "button", "writes": "UiCommand::SwitchWorkspace", "undo": false, "continuous": false, "src": ["ui/workspace_bar.rs:144"]}
{"t": "act", "surface": "shell.workspace_bar", "label": "Cancel job run", "input": "button", "writes": "UiCommand::CancelJobRun", "undo": false, "continuous": false, "src": ["ui/workspace_bar.rs:89", "controller/events/mod.rs:922"]}
{"t": "act", "surface": "shell.status_bar", "label": "Cancel all jobs", "input": "button", "writes": "UiCommand::CancelCompute -> local:compute.cancel_all", "undo": false, "continuous": false, "src": ["ui/status_bar.rs:126", "controller/events/mod.rs:921"]}
{"t": "act", "surface": "shell.status_bar", "label": "Warnings count", "input": "button", "writes": "local:show_load_warnings", "undo": false, "continuous": false, "src": ["ui/status_bar.rs:155", "controller.rs:729"]}
{"t": "act", "surface": "shell.unsaved_guard", "label": "Save & <verb>", "input": "button", "writes": "ProjectSession::save then the guarded action", "undo": false, "continuous": false, "src": ["app/export.rs:491", "app/file_dialog.rs:331"]}
{"t": "act", "surface": "shell.unsaved_guard", "label": "Discard & <verb>", "input": "button", "writes": "local:gui.dirty=false then the guarded action", "undo": false, "continuous": false, "src": ["app/export.rs:491"]}
{"t": "act", "surface": "shell.unsaved_guard", "label": "Cancel", "input": "button", "writes": "local:unsaved_guard=None", "undo": false, "continuous": false, "src": ["app/export.rs:491"]}
{"t": "act", "surface": "shell.load_warnings", "label": "Close", "input": "button", "writes": "local:show_load_warnings=false", "undo": false, "continuous": false, "src": ["app.rs:1486"]}
{"t": "act", "surface": "shell.load_refusal", "label": "Close and Copy (2 buttons); expand retired keys", "input": "button", "writes": "local:load_refusal cleared; clipboard text", "undo": false, "continuous": false, "src": ["ui/load_refusal_modal.rs:93"]}
{"t": "act", "surface": "shell.plan_resolution", "label": "Use required resolution or Cancel", "input": "button", "writes": "local:accept_plan_resolution or cancel_plan_resolution", "undo": false, "continuous": false, "src": ["ui/generation_resolution_modal.rs:24", "controller/events/toolpath.rs:731"]}
{"t": "act", "surface": "shell.preferences", "label": "Edit a setting (7 categories: General, Memory, Display, Simulation, Files and libraries, Diagnostics, Automation read-only)", "input": "text", "writes": "local:PreferencesState draft", "undo": false, "continuous": false, "src": ["ui/preferences.rs:718", "ui/preferences.rs:1132"]}
{"t": "act", "surface": "shell.preferences", "label": "Apply (also Enter in memory size field)", "input": "button", "writes": "AppEvent::ApplyPreferences -> settings file write, memory budget, live settings", "undo": false, "continuous": false, "src": ["ui/preferences.rs:632", "controller/events/preferences.rs:69"]}
{"t": "act", "surface": "shell.preferences", "label": "Cancel, Escape or close cross", "input": "button", "writes": "local:state.preferences=None", "undo": false, "continuous": false, "src": ["ui/preferences.rs:541"]}
{"t": "read", "surface": "shell.status_bar", "data": "model count and triangle total", "source": "session.models(), mesh triangle counts", "type": "usize", "bulk": "small", "when": "frame", "query": null, "src": ["ui/status_bar.rs:42", "ui/status_bar.rs:65"]}
{"t": "read", "surface": "shell.status_bar", "data": "verdict line", "source": "ui::freshness::verdict_report", "type": "OpReport-derived", "bulk": "small", "when": "frame", "query": null, "src": ["ui/status_bar.rs:42", "ui/verdict.rs:1"]}
{"t": "read", "surface": "shell.status_bar", "data": "4 lane snapshots (state, queue depth, elapsed, job, phase)", "source": "AppController::lane_snapshots", "type": "[LaneSnapshot; 4]", "bulk": "small", "when": "frame", "query": null, "src": ["controller.rs:703", "ui/status_bar.rs:282"]}
{"t": "read", "surface": "shell.status_bar", "data": "load warnings count, gui.dirty", "source": "AppController::load_warnings, GuiState.dirty", "type": "usize, bool", "bulk": "small", "when": "frame", "query": null, "src": ["controller.rs:719", "ui/status_bar.rs:143"]}
{"t": "read", "surface": "shell.workspace_bar", "data": "job progress text", "source": "state.job_run.progress_text", "type": "String", "bulk": "small", "when": "frame", "query": null, "src": ["ui/workspace_bar.rs:24"]}
{"t": "read", "surface": "shell.workspace_bar", "data": "tab dots", "source": "freshness::verdict_report; simulation freshness", "type": "tone", "bulk": "small", "when": "frame", "query": null, "src": ["ui/workspace_bar.rs:24"]}
{"t": "read", "surface": "shell.menu", "data": "enabled state and refusal text of each row", "source": "ui::actions::enabled", "type": "Result<(),Cow<str>>", "bulk": "list", "when": "frame", "query": null, "src": ["ui/actions.rs:829"]}
{"t": "read", "surface": "shell.menu", "data": "recent project paths and file existence", "source": "app_settings.paths.recent_projects", "type": "Vec<PathBuf>", "bulk": "list", "when": "frame", "query": null, "src": ["ui/actions.rs:713", "ui/actions.rs:269"]}
{"t": "read", "surface": "shell.toasts", "data": "active notifications", "source": "AppController::active_notifications", "type": "Vec<Notification>", "bulk": "list", "when": "frame", "query": null, "src": ["controller.rs:800", "app.rs:1527"]}
{"t": "read", "surface": "shell.load_warnings", "data": "warning strings", "source": "AppController::load_warnings", "type": "&[String]", "bulk": "list", "when": "frame", "query": null, "src": ["controller.rs:719", "app.rs:1486"]}
{"t": "read", "surface": "shell.load_refusal", "data": "typed load error and path", "source": "AppController::load_refusal", "type": "LoadRefusal{path, SessionError}", "bulk": "small", "when": "frame", "query": null, "src": ["controller.rs:734", "ui/load_refusal_modal.rs:93"]}
{"t": "read", "surface": "shell.preferences", "data": "settings file values", "source": "io::app_settings::load", "type": "AppSettings", "bulk": "small", "when": "demand", "query": null, "src": ["controller/events/preferences.rs:42", "io/app_settings.rs:1"]}
{"t": "read", "surface": "shell.preferences", "data": "system memory and current budget", "source": "system memory probe, compute backend budget", "type": "bytes", "bulk": "small", "when": "demand", "query": null, "src": ["controller/events/preferences.rs:42"]}
{"t": "read", "surface": "shell.preferences", "data": "present mode status", "source": "present_mode::status_text", "type": "(Option<String>, Option<&str>, Option<String>)", "bulk": "small", "when": "demand", "query": null, "src": ["present_mode.rs:208", "controller/events/preferences.rs:42"]}
{"t": "read", "surface": "shell.preferences", "data": "env override names", "source": "std::env (RS_CAM_TOOL_DIR, RS_CAM_MACHINE_DIR, RUST_LOG, RS_CAM_PRESENT_MODE)", "type": "bool/String", "bulk": "small", "when": "frame", "query": null, "src": ["ui/preferences.rs:1008", "ui/preferences.rs:1050"]}
{"t": "read", "surface": "shell.window", "data": "screenshot image", "source": "egui screenshot event", "type": "ColorImage", "bulk": "bulk", "when": "demand", "query": null, "src": ["app.rs:928"]}
{"t": "rule", "surface": "shell.menu", "rule": "One table gives each action its label, menu, key, scope, event and enabled rule.", "owner": "viz_ui", "kind": "order", "sentry": "each_action_has_one_row_and_a_label", "src": ["ui/actions.rs:259", "ui/actions.rs:942"]}
{"t": "rule", "surface": "shell.menu", "rule": "Each disabled row shows a reason (no recent projects, no selection, no setup, no results, job running, fewer than two tools, no 3D model).", "owner": "viz_ui", "kind": "refusal", "sentry": null, "src": ["ui/actions.rs:829"]}
{"t": "rule", "surface": "shell.menu", "rule": "Run simulation needs one generated enabled toolpath.", "owner": "viz_ui", "kind": "validation", "sentry": null, "src": ["ui/actions.rs:829"]}
{"t": "rule", "surface": "shell.shortcuts_keys", "rule": "Keys match exact modifiers; a focused text field owns plain keys and Ctrl+Z/Y/A/C/V/X; a disabled action does not consume the key.", "owner": "viz_ui", "kind": "order", "sentry": "no_two_rows_of_one_scope_share_a_key", "src": ["ui/actions.rs:1316"]}
{"t": "rule", "surface": "shell.shortcuts_keys", "rule": "Each workspace has its key scopes; Readiness has no viewport scope.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/actions.rs:1353"]}
{"t": "rule", "surface": "shell.shortcuts_keys", "rule": "Keys run before the UI draws; Escape closes one surface and never changes the workspace.", "owner": "viz_controller", "kind": "order", "sentry": null, "src": ["app/input.rs:445", "app/input.rs:581"]}
{"t": "rule", "surface": "shell.menu", "rule": "Playback Slower/Faster step by 2 and stay in 10 to 50000.", "owner": "viz_ui", "kind": "default", "sentry": "the_speed_steps_stay_in_their_range", "src": ["ui/actions.rs:172", "ui/actions.rs:1416"]}
{"t": "rule", "surface": "shell.menu", "rule": "The recent list holds 19 paths at most; a missing file shows as a disabled row.", "owner": "viz_ui", "kind": "default", "sentry": null, "src": ["ui/actions.rs:713", "ui/actions.rs:717"]}
{"t": "rule", "surface": "shell.window", "rule": "A successful open or save to a new path puts the path first in the recent list and writes it to the settings file.", "owner": "viz_controller", "kind": "derivation", "sentry": null, "src": ["app.rs:1073"]}
{"t": "rule", "surface": "shell.unsaved_guard", "rule": "New, Open and Open recent ask when the project is dirty; Save as always opens the dialog.", "owner": "viz_controller", "kind": "refusal", "sentry": "new_and_save_as_keep_the_guard_s3", "src": ["app.rs:74"]}
{"t": "rule", "surface": "shell.unsaved_guard", "rule": "Quit and OS close ask only when dirty and [general] confirm_unsaved_quit is on.", "owner": "viz_state", "kind": "validation", "sentry": "the_quit_guard_reads_the_setting", "src": ["state/app_settings.rs:94", "app.rs:1131"]}
{"t": "rule", "surface": "shell.unsaved_guard", "rule": "A failed or cancelled save keeps the dialog open and keeps the project.", "owner": "viz_controller", "kind": "refusal", "sentry": null, "src": ["app/export.rs:545"]}
{"t": "rule", "surface": "shell.window", "rule": "Edits mark gui.dirty; save and load clear it.", "owner": "viz_controller", "kind": "freshness", "sentry": null, "src": ["controller/io.rs:480", "controller/io.rs:500"]}
{"t": "rule", "surface": "shell.window", "rule": "Open or New resets undo history, simulation, collision markers, focus, pending dialogs, warnings and picks the workspace from the models.", "owner": "viz_controller", "kind": "order", "sentry": null, "src": ["controller/io.rs:585"]}
{"t": "rule", "surface": "shell.window", "rule": "Undo covers stock, post, tool, toolpath parameter, machine, obstacle, head and shoe edits, model drawing edits, and a bore added from a drill. Nothing else.", "owner": "viz_controller", "kind": "undo", "sentry": null, "src": ["controller/events/undo.rs:13"]}
{"t": "rule", "surface": "shell.window", "rule": "A load sets auto_regen from the operation default, so only 2.5D operations regenerate on load.", "owner": "viz_controller", "kind": "default", "sentry": null, "src": ["controller/io.rs:540"]}
{"t": "rule", "surface": "shell.window", "rule": "The controller sweeps stale auto-regen operations about 500 ms after an edit, and not while a generation plan runs.", "owner": "viz_controller", "kind": "freshness", "sentry": null, "src": ["controller.rs:848"]}
{"t": "rule", "surface": "shell.window", "rule": "One menu or wizard modal at a time: close_modals_for_exclusivity closes the others and keeps a running planner.", "owner": "viz_state", "kind": "order", "sentry": null, "src": ["state/mod.rs:726"]}
{"t": "rule", "surface": "shell.toasts", "rule": "Toast life is [general] toast_info/warning/error_seconds, fixed at push time; the gc drops expired ones.", "owner": "viz_controller", "kind": "default", "sentry": null, "src": ["controller.rs:104", "controller.rs:821"]}
{"t": "rule", "surface": "shell.toasts", "rule": "push_error shows VizError::user_message and logs it; a load refusal goes to the modal, not a toast.", "owner": "viz_controller", "kind": "format", "sentry": null, "src": ["controller.rs:750"]}
{"t": "rule", "surface": "shell.status_message", "rule": "The status message expires after 5 s.", "owner": "viz_controller", "kind": "default", "sentry": null, "src": ["controller.rs:831"]}
{"t": "rule", "surface": "shell.load_warnings", "rule": "A model relink removes that model's load warning.", "owner": "viz_controller", "kind": "freshness", "sentry": null, "src": ["controller/io.rs:466"]}
{"t": "rule", "surface": "shell.preferences", "rule": "Apply validates the draft, writes the file, sets the budget, then applies live values; a failed write changes nothing; unknown keys stay.", "owner": "viz_controller", "kind": "order", "sentry": "a_failed_write_changes_nothing", "src": ["controller/events/preferences.rs:69"]}
{"t": "rule", "surface": "shell.preferences", "rule": "A custom memory size needs binary units and must be above 0; numbers have min-max messages from core limits.", "owner": "viz_ui", "kind": "validation", "sentry": "a_custom_size_reads_binary_units_and_refuses_bad_sizes", "src": ["ui/preferences.rs:438"]}
{"t": "rule", "surface": "shell.preferences", "rule": "Window size, log level and present mode need a restart.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/preferences.rs:632", "controller/events/preferences.rs:69"]}
{"t": "rule", "surface": "shell.preferences", "rule": "Startup applies show-all, colour mode, display mode, simulation defaults and overlays; a new or opened project applies simulation defaults again.", "owner": "viz_state", "kind": "default", "sentry": "the_startup_settings_reach_the_state", "src": ["state/app_settings.rs:56", "state/app_settings.rs:68"]}
{"t": "rule", "surface": "shell.file_dialog", "rule": "Only one native dialog runs at a time; a second request does nothing.", "owner": "viz_controller", "kind": "refusal", "sentry": "file_dialogs_run_off_the_frame_f218", "src": ["app/file_dialog.rs:226"]}
{"t": "rule", "surface": "shell.file_dialog", "rule": "The default project name is project.toml in the current directory of the project with a TOML filter.", "owner": "viz_controller", "kind": "default", "sentry": null, "src": ["app.rs:102"]}
{"t": "rule", "surface": "shell.file_dialog", "rule": "Export of several files stops at the first write failure and reports it.", "owner": "viz_controller", "kind": "order", "sentry": null, "src": ["app/file_dialog.rs:338"]}
{"t": "rule", "surface": "shell.window", "rule": "Present mode: --mcp gives AutoNoVsync, else AutoVsync; env RS_CAM_PRESENT_MODE wins over settings.", "owner": "viz_ui", "kind": "default", "sentry": null, "src": ["present_mode.rs:151"]}
{"t": "rule", "surface": "shell.window", "rule": "The GPU upload runs only when an upload flag or the overlay key changes.", "owner": "viz_ui", "kind": "view", "sentry": "a_display_mode_change_fires_the_upload", "src": ["app.rs:1270", "app.rs:1793"]}
{"t": "rule", "surface": "shell.window", "rule": "A model path is classified to STL, SVG, DXF or STEP import by core infer_kind_from_path.", "owner": "viz_ui", "kind": "derivation", "sentry": null, "src": ["ui/mod.rs:73"]}
{"t": "hard", "surface": "shell.window", "what": "The frame loop drains compute results and MCP requests, auto-regenerates and uploads GPU data.", "why": "A server must do this work without a paint; a browser cannot be the clock.", "src": ["app.rs:983", "app.rs:1014", "host.rs:294"]}
{"t": "hard", "surface": "shell.window", "what": "An off-frame pump ticks every 250 ms while work is outstanding.", "why": "The worker channels send no wake; a server needs its own notify path.", "src": ["host.rs:153", "app.rs:1044"]}
{"t": "hard", "surface": "shell.file_dialog", "what": "Open, save and folder dialogs give local paths to core.", "why": "A browser has no local paths; upload, download and server-side file choice are needed.", "src": ["app/file_dialog.rs:108", "app/file_dialog.rs:311"]}
{"t": "hard", "surface": "shell.preferences", "what": "Settings live in a local TOML file, env vars override it, and tool and machine libraries are local directories.", "why": "A server owns per-user settings; two clients share one file.", "src": ["ui/preferences.rs:1008", "controller/events/preferences.rs:69"]}
{"t": "hard", "surface": "shell.window", "what": "Menu, status bar and tabs call core-derived verdict and enabled checks every frame.", "why": "A web client needs pushed state or cached derived values.", "src": ["ui/actions.rs:829", "ui/status_bar.rs:42", "ui/workspace_bar.rs:24"]}
{"t": "hard", "surface": "shell.window", "what": "Keyboard shortcuts Ctrl+O, Ctrl+S, Ctrl+Z and F12 overlap browser keys.", "why": "A browser intercepts some of these keys.", "src": ["ui/actions.rs:263", "ui/actions.rs:271", "ui/actions.rs:340", "ui/actions.rs:645"]}
{"t": "hard", "surface": "shell.window", "what": "The quit guard intercepts the OS close event and saves before close.", "why": "A browser only offers beforeunload with fixed text.", "src": ["app.rs:1131", "app/export.rs:491"]}
{"t": "hard", "surface": "shell.window", "what": "Window size, present mode and minimise handling are desktop only.", "why": "These have no web meaning.", "src": ["lib.rs:48", "present_mode.rs:151", "host.rs:294"]}
```

## Notes

### Frame loop order (`app.rs`, `RsCamApp::draw_frame`, from line 1127)

Work means a step that is not drawing.

1. Work: intercept OS close when the project is dirty (guard Quit).
2. Work: handle screenshot events (MCP first, else save to file).
3. Work: handle an F12 request (waits while the camera moves).
4. Work: automation begin; `begin_mcp_frame` and `pump_dispatch` (compute results, MCP requests, MCP screenshot and ui_input).
5. Work: camera advance; repaint requests for MCP highlights and a 100 ms MCP heartbeat.
6. Work: overlay upload key compare, selection detector, flash expiry.
7. Work: `discharge_panel_side_effects`; GPU upload if pending; hover and tab uploads.
8. Work: keyboard shortcuts (before the UI).
9. Draw: menu bar, workspace bar, workspace layout.
10. Draw: modals and windows (preflight, pin wizard, export wizard, multitool planner, vendor data, tool library, setup deletion, import, plan resolution, machine library, preferences, sim trace, shortcuts).
11. Work: `handle_events` applies all queued events (line 1432); remember recent project.
12. Draw: unsaved dialog (line 1436); load checkpoint (work, line 1451); load warnings and load refusal modals; toasts (with `gc_notifications`, repaint after 1 s).
13. Work: playback advance (line 1569); live simulation stock (line 1582).
14. Work: `process_auto_regen`, `process_reach_overlay`, `process_model_faces`, `process_model_pick_index`.
15. Work: repaint requests (deferred completions, busy lanes, playback, camera motion); minimise lever; finish ui_input pass; auto screenshot; `end_mcp_frame` (line 1681).

`off_frame_pump` (`app.rs:1014`) runs steps 4 (part) and 14 and the MCP beat without a paint. `needs_pump_tick` (`app.rs:1044`) arms a 250 ms tick while work waits.

### File dialogs (`app/file_dialog.rs`)

A thread named `file-dialog` runs each dialog. The slot holds one dialog. A second request does nothing and gives no message. The frame and the panels stay live [I]. A cancel frees the slot.

`AfterPick` targets: import model, relink model, load GRBL settings, open project, save project, save for the guard, write G-code, wizard file, wizard folder (per setup or per toolpath; a run book sits beside per-setup files), combined G-code, setup G-code, setup sheet, SVG preview.
The only folder pick is the wizard folder. Preferences have no dialog target.

### Modals and what blocks behind them

- `egui::Modal` (input behind is blocked [I]): load warnings, load refusal, plan resolution. The import, setup deletion and trace modals belong to other areas.
- `egui::Window` (input behind is not blocked [I]): unsaved guard, Preferences, shortcuts. The keyboard handlers still run when a Window is open.
- The trace modal owns the Simulation keys while it is open (`app/input.rs:581`).

### Unsaved guard

`UnsavedGuard` = Quit, OpenJob, NewProject, OpenRecent(path) (`app.rs:33`). Buttons are Save & verb, Discard & verb, Cancel. Discard clears `gui.dirty`. A project with no path opens the save dialog; the dialog stays, and the pick saves and then runs the action. A save failure gives an Error toast. MCP routes are outside this area.

### Notices

- Toast: `AppController::push_notification` or `push_error`. Callers are in many files (controller events, app file dialog, export, input, MCP). Severity Info, Warning, Error. Life 4, 6, 8 s by default. The raiser makes the text; `push_error` uses `VizError::user_message`. The MCP path uses `McpOutcome::notification`. Only 4 toasts show; an Error always shows.
- Status line: `set_status` (machine library acts in `controller/events/model.rs`). Life 5 s. Drawn in the Setup layout.
- Persistent notices: status bar warnings count and the SIM and Modified badges; simulation preview quality notice.

### Persistent settings (core `settings`, file `settings.toml`, env `RS_CAM_SETTINGS`)

| Section | Fields | View-only |
|---|---|---|
| [memory] | limit | no (compute budget) |
| [general] | window_width, window_height, toast_*_seconds | yes |
| [general] | undo_depth, confirm_unsaved_quit | no (behaviour) |
| [display] | show_all_toolpaths, toolpath_colour_mode, mouse_scheme, display_mode, overlays | yes |
| [simulation] | playback_speed, stock_view, stock_opacity | yes |
| [paths] | tool_library, machine_library | no (which data loads) |
| [paths] | screenshots, recent_projects | yes |
| [diagnostics] | save_cut_trace, cut_trace_retain, artifact_dir, log_level | no (artifacts and logs) |
| [diagnostics] | present_mode | yes (display timing) |

The classification in the last column is mine [I]. No field is part of a project file.
`save_recent_projects` is a second writer of the file. `io/app_settings.rs` only re-exports core. The Preferences draft is separate from the live settings until Apply.

## Not covered

- `app/input.rs`: `handle_events` arms (lines 14-440) read in part; the dispatch of each event is in the output only where a row cites it.
- `present_mode.rs`: lines after about 370 (report, capture layer, tests) not read.
- Test modules of the area files: names only, bodies mostly not read.
- `app.rs`: GPU upload bodies (`upload_gpu_data`) not read; another area owns the viewport.
- Menu targets of other areas (tool library, multi-tool planner, add toolpath, import dialog): their `Command` writes are not followed; such rows say `unknown` for undo.
