# Stage 3 P5 report: the keys, Escape and the shortcuts window

Design: `STAGE3_DESIGN.md` §2.1, §2.5, §2.6, §3 step 5, §4. Nothing is
committed.

## What P5 builds

- `ui/actions.rs`:
  - `workspace_scopes(Workspace)` gives the key scopes of each workspace.
  - `dispatch_workspace_keys` dispatches each scope other than Global.
    `menu_bar::draw` still dispatches Global.
  - The new row `ActionId::Screenshot` (F12, Global, `MenuId::None`)
    documents the F12 reader of `app.rs`.
  - The PickEnd label is now "Cancel the box or end picking".
  - FitSelection (F) moves from Authoring to Viewport.
- `app/input.rs`:
  - The two key handlers do these steps, in this order:
    1. The shortcuts window takes Escape (`shortcuts_window::close_on_escape`).
    2. The dock surfaces take Escape (`escape_closes_a_viewport_surface`).
    3. The pick mode keys (Setup, Toolpaths and Readiness only).
    4. `dispatch_workspace_keys`.
  - The handlers lose every plain key arm, `handle_overlay_shortcuts`,
    the playback arms and the Simulation Escape → `SwitchWorkspace(Toolpaths)` arm.
  - No `key_pressed(` call stays in the file.
- `ui/shortcuts_window.rs` is rebuilt from the table. It has these sections:
  - one section for each menu, in menu order
  - "Other keys" (Go to Simulation, Screenshot)
  - "Pick mode"
  - "Viewport mouse" (`interaction::input::rows(scheme)` plus `MOUSE_ROWS`)

  The body is a `ScrollArea` with `max_height` and `min_scrolled_height` =
  `content_rect.height - 4 * SPACE_7`. The window does not resize.
  The I (isolation) line goes, and so do the F, Ctrl+A and Tab duplicates
  and "Escape: Back to Toolpaths".
- Docs: `ui/CLAUDE.md` (4000 bytes; the file map line and two sentries),
  `app/CLAUDE.md` (3966 bytes; the `input.rs` line), and `ATLAS_PROCEDURE.md`
  (the Escape rule: Escape never changes the workspace, and the second-click
  workaround is deleted).

## Where the code differs from the design

- The pick mode keys (Escape, Tab, Ctrl+A) stay as literal `consume_key`
  calls in `app/input.rs`. `pick_mode_picks_by_kind_p4_5` pins the literal
  Tab call. The s3 test ties each literal to its PickMode row.
- F12 stays in `app.rs:1105` (`app.rs` is not mine). The s3 test ties
  `key_pressed(egui::Key::F12)` to the Screenshot row.
- F moves to the Viewport scope. Injection 6 names a clash "in
  Simulation", so F must be live in Simulation.
- Readiness runs the Authoring and PickMode scopes, not Viewport.
- No advisor tool exists in this session, so I did not call the advisor.

## Key behaviour changes (before → after)

| Key | Before | After |
|---|---|---|
| Escape in Simulation | switch to Toolpaths | no workspace change (R5) |
| Escape, shortcuts window open | no own handler | closes the window first |
| Plain keys with an extra modifier (Ctrl+G, Shift+Delete, Shift+Space, Shift+arrows, ...) | fire | do not fire (`matches_exact`) |
| Each table key | read, not consumed | consumed |
| Space, arrows, Home, End, `[`, `]` in Simulation without results | send the event or change the speed | off (`needs_results`) |
| F | Setup, Toolpaths, Readiness | Setup, Toolpaths, Simulation |
| O, S, P, R, X, `,`, `.`, `[`, `]` | write the state directly | `AppEvent::View`, applied in the same frame by `handle_events` |

## The Escape table after P5 (first reader wins)

1. A focused text field (egui).
2. `shortcuts_window::close_on_escape` (both handlers).
3. `escape_closes_a_viewport_surface` (the dock popover or the catalogue).
4. The pick mode: cancel the box, else end picking (`input.rs:473`).
5. Each surface reads its own Escape: `preferences.rs:560`,
   `generation_resolution_modal.rs:47`, `feeds/envelope.rs:975`,
   `overlays/panel.rs:951`, `app/viewport.rs:1552`, the modals.

No reader changes the workspace.

## The keys outside the table, with the reason

- Each surface's own Escape (list above): it closes that surface only.
- Enter in the Preferences memory field (`preferences.rs:839`): a field commit.
- The pick mode literals: a sentry pins them, and the s3 test checks them against the rows.
- F12 in `app.rs`: the file is not mine. The Screenshot row documents it.
- The mouse rows: these are pointer gestures, not keys.
- The egui widget keys (Tab focus, text editing).
- The MCP `KeyParam` mapping in `mcp_server.rs`: synthetic input, not a binding.

## New automation ids

None. The window title stays "Keyboard Shortcuts". The Screenshot row is
`MenuId::None`, so it is not a menu item.

## Injections

- Injection 2: an Escape arm that pushes `SwitchWorkspace(Toolpaths)` in
  `handle_simulation_shortcuts`. `the_key_handlers_send_no_workspace_switch_r5`
  goes red: "app/input.rs sends SwitchWorkspace from 2 places". I restored
  the file with `command cp -f`. `diff` against the backup is empty.
- Injection 6: StepForward gets `key(NONE, Key::F)`.
  `each_key_is_unique_in_the_scopes_of_a_workspace_s3` goes red:
  "Simulation: ... logical_key: F } is the key of StepForward and of
  FitSelection". I restored the file the same way. `diff` is empty.

## Gates

- `escape_never_changes_the_workspace_r5`: `test result: ok. 4 passed`
- `the_shortcut_window_scrolls_and_lists_each_key_once_s3`: `test result: ok. 4 passed`
- `pick_mode_picks_by_kind_p4_5`: `ok. 16 passed`
- `mcp_escape_hatches`: `ok. 8 passed`
- `the_sim_chart_seeks_on_a_dot_p17`: `ok. 14 passed`
- `the_menus_read_one_action_table_s3`: `ok. 4 passed`
- `new_and_save_as_keep_the_guard_s3`: `ok. 4 passed`
- `viewport_draws_selected_only_wp27`: `FAILED. 12 passed; 1 failed` (see below)
- Other tests that read `input.rs`: `command_surface_completeness` (17),
  `effects_are_stamped_wp19` (4), `file_dialogs_run_off_the_frame_f218` (3),
  `non_egui_sites_write_through_commands_wp6b` (7),
  `open_guard_asks_before_discarding_g_openguard` (8) and
  `workspace_menu_complete_g_wsmenu` (10) all pass.
- `cargo test -p rs_cam_viz -q --lib`: `test result: ok. 745 passed; 0 failed; 2 ignored` (one run, no hang).
- The full clippy line: exit 0, no warning from the workspace.
- `rustfmt --edition 2024 --check`: clean on the five Rust files.

## Breaks: red sentries outside my files

The design deletes code that these tests pin. I did not edit them. I propose these fixes:

1. `viewport_draws_selected_only_wp27.rs:301` `ur5_has_no_isolate_routes`:
   "non-vacuity: input lost `show_all_toolpaths`". Fix: read
   `src/ui/actions.rs` with the same anchor (`actions.rs:1035`).
2. `cut_metric_cards_read_the_gate_g_cutcards.rs:881`
   `the_open_button_opens_the_trace_modal_g_cutcards`: "the workspace Escape
   arm is gone". Fix: assert that `close_on_escape(` comes after the
   `open_trace.is_some()` guard in `handle_simulation_shortcuts`.
3. `the_viewport_dock_reaches_every_option_g_vpdock.rs:291`
   `escape_is_consumed_before_the_workspace_handler_g_vpdock`: "the
   Simulation Escape arm is gone". Fix: assert that
   `escape_closes_a_viewport_surface` comes before `dispatch_workspace_keys`.
4. `the_viewport_dock_reaches_every_option_g_vpdock.rs:354`
   `o_opens_the_catalogue_and_shift_o_is_retired_g_vpdock`: "input.rs must
   bind the bare `O` once; found []". Fix: assert the one row
   `key(NONE, Key::O)` (ToggleOverlayCatalogue) in `actions.rs`. Exact
   modifier match keeps Shift+O off.

## Open points

- The Preferences Escape (`preferences.rs:560`) loses to the pick mode
  Escape when both are live. The pick mode reads the key first. This was
  true before P5, and the code is in another file.
- F12 moves into the dispatch when `app.rs` is in scope.
- The red sentries above need the lead's fix before a commit.
