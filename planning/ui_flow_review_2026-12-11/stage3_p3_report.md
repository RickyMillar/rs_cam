# Stage 3 P3 report: New project, Save project as, Open recent

Date: 2026-12-15. Agent: rs-cam-implementer. No commit.

## What I built

- `app.rs`: `UnsavedGuard` is `pub` and has two new variants:
  `NewProject` and `OpenRecent(PathBuf)`. It is no longer `Copy`.
  The pure `project_file_step(&AppState, &AppEvent) -> Option<ProjectFileStep>`
  decides the first step:
  - New project and Open recent give `Ask(guard)` when `gui.dirty`, else `Proceed(guard)`.
  - Save project as always gives `Dialog { request, then: AfterPick::SaveJob }`.
  `project_save_request(current)` builds the one save dialog: the filter
  "TOML project", and the name and folder of the current path, else
  `project.toml`. `remember_recent_project` runs each frame after
  `handle_events`. When `gui.file_path` changes to a path, the function
  pushes the absolute path to the front of the list. Then it writes
  `[paths] recent` to the settings file.
- `app/input.rs`: one arm, before `SaveJob`, sends the three events through
  `project_file_step` (`run_project_file_step`). `Proceed` calls
  `proceed_past_unsaved_guard`, the routine of the dialog. `new_project()`
  calls `AppController::new_project` and resets the camera with
  `fit_to_first_model`. `SaveJob` with no path uses `project_save_request`.
- `controller/io.rs`: the reset tail of `open_job_from_path` moves into the
  private `install_project`. `new_project()` calls it with
  `ProjectSession::new_empty()` and `GuiState::new()`, the values that
  `AppState::new` uses at the app start. One reset serves both doors.
- `app/export.rs`: the guard dialog clones the guard. It has the arms
  `NewProject => self.new_project()` and
  `OpenRecent(path) => self.open_job_from_picked(&path)`. The guard's save
  dialog uses `project_save_request`.
- `ui/mod.rs`: new `AppEvent::OpenRecentProject(PathBuf)`.
- `controller/events/mod.rs`: the two `// P3:` lines go; the pass-through
  arm names `OpenRecentProject(_)`.
- `ui/actions.rs`: `recent_projects` reads
  `state.app_settings.paths.recent_projects`. `recent_project_rows` gives
  each path with `Ok` or `Err("File not found.")` (`Path::is_file`).
  An empty list keeps the off item "Open recent" ("No recent projects.").
  A list that is not empty gives a submenu with one item for each path.
  `RECENT_PROJECTS_MAX` = 19. The doc comment holds the derivation:
  (700 − 4 × (`ROW_ACTION` + `SPACE_2`)) / 30. The four pitches are the menu bar,
  "New project", "Open project…", and one pitch for the three egui menu
  margins. The sentry checks that the egui margin fits in that pitch.
- Core `settings/mod.rs`: `PathSettings::recent_projects` (TOML
  `[paths] recent`), `push_recent_project(path, max)`, the reader
  `path_list`, the writer `put_path_list`. A second writer,
  `save_recent_projects` / `merged_recent_text`, writes that one key only.
  `save_to` now uses the two private helpers `read_existing` and
  `write_through_rename`.

## Differences from the design

- The recent push is in `app.rs`, a detector on `gui.file_path`. It is not
  in the open and save paths. `file_path` changes only after a successful
  open or a save to a new path, from every door (menu, key, guard dialog,
  MCP). The controller has no settings file path, and tests never write
  the user settings file.
- The submenu label is `path.display()` (the full path).

## Edits outside the brief

- `crates/rs_cam_core/src/settings/tests.rs`: two `PathSettings` literals
  have no `..`, so they need the new field. The every-key literal now holds
  two recent paths. Five new tests: round trip under `[paths] recent`,
  an old file with no key, a bad item warns, push front/no repeat/cap,
  the recent writer keeps the other keys.
- `crates/rs_cam_viz/src/app/export.rs` (guard arms, clone, save request).
- `crates/rs_cam_viz/src/controller/io.rs` (`install_project`, `new_project`).
- `crates/rs_cam_viz/src/ui/mod.rs` (the event variant, named in the brief).

## Injections

- Injection 7: `AppEvent::NewProject => Some(ProjectFileStep::Proceed(..))`
  in `project_file_step`. Result: red,
  `new_project_on_unsaved_changes_asks_first` (left `Some(Proceed(NewProject))`,
  right `Some(Ask(NewProject))`), 7 passed, 1 failed. Restored with
  `command cp -f`. `git diff` shows the original line again. Green after.

## Moved text (old, new, why)

- Save dialog filter "TOML Job" → "TOML project"; default name `job.toml` →
  `project.toml`; Open dialog filter "TOML Job" → "TOML project". Reason: R1
  word "project". No test pinned the old text.
- Guard verbs: New project "New project", Open recent "Open project".
  Consequence: "A new project will replace this one." The Open recent
  guard uses the Open text.

## Test results

- core `--lib settings`: `test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 2998 filtered out`
- `new_and_save_as_keep_the_guard_s3`: `test result: ok. 8 passed; 0 failed`
- `file_dialogs_run_off_the_frame_f218`: `test result: ok. 3 passed; 0 failed`
- `the_menus_read_one_action_table_s3`: `test result: ok. 4 passed; 0 failed`
- `open_guard_asks_before_discarding_g_openguard`: `test result: ok. 8 passed; 0 failed`
- viz `--lib`: `test result: ok. 744 passed; 0 failed; 2 ignored`
- `rs_cam_mcp`: `test result: ok. 42 passed; 0 failed` (and one 0-test binary)
- `rs_cam_cli`: 23 `test result: ok` lines, 0 FAILED
- clippy (full line): exit 0, no warning from the workspace.
- `rustfmt --edition 2024 --check`: clean on each changed file.

## Breaks

- `UnsavedGuard` is no longer `Copy`; it is `pub` (was `pub(crate)`).
- The save and open dialog texts above.
- `[paths] recent` is a new settings key. An old file loads with an empty list.

## Open points

- Open and New project do not clear the undo history (this was already so
  for Open). An undo after New project can act on the old project.
- Preferences ▸ Apply writes its draft (read at window open) through
  `save_to`. If a project opens while the window is open, Apply writes the
  old recent list.
- `crates/rs_cam_core/src/settings/CLAUDE.md` does not name the second
  writer `save_recent_projects`.
- No GUI test clicks a recent item in a harness; the rows and the event are
  tested as pure functions.
