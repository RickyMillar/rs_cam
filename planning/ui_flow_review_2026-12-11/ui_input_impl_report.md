# `ui_input` implementation report (2026-12-11)

## What I built

The MCP tool `ui_input` plays synthetic pointer and keyboard input in the GUI
window. An agent opens a menu, a drop-down list, a drawer, a tooltip or a
wizard step with it. Then the agent photographs the window with
`screenshot_gui`. The reply is deferred, as the `screenshot_gui` reply is.

## Files changed (line ranges from `git diff -U0`)

| File | Lines | Change |
|---|---|---|
| `crates/rs_cam_mcp/src/server.rs` | 1016-1142 | `UiInputParam`, `UiInputActionParam`, `PointerButtonParam`, `ModifiersParam`, `KeyParam` |
| `crates/rs_cam_mcp/src/server.rs` | 4404-4407, 4509 | the `build_info().features` token `ui_input`; the frozen-list entry |
| `crates/rs_cam_mcp/src/server.rs` | 5056-5129 | the test `ui_input_param_deserializes` |
| `crates/rs_cam_viz/src/app/synthetic_input.rs` | new, 385 lines | `InputAction`, `validate`, `SyntheticFrame`, `InputSequencer` |
| `crates/rs_cam_viz/src/app/synthetic_input/tests.rs` | new, 410 lines | 9 tests: 7 sequencer tests, 2 bare `egui::Context` tests |
| `crates/rs_cam_viz/src/app.rs` | 16, 855-857, 930-940, 1480-1485 | `pub mod synthetic_input`; `pump_mcp_ui_input` in `pump_dispatch`; `raw_input_hook`; `finish_ui_input_pass` at the end of `draw_frame` |
| `crates/rs_cam_viz/src/host.rs` | 84-88, 113-121 | the proxy doc; the `raw_input_hook` forward with `try_borrow_mut` |
| `crates/rs_cam_viz/src/ui_command.rs` | 180-188, 592-599 | `UiInputArgs`; the `UiInput` row (`gui: Skip`, `mcp: Reached`, `cli: Skip`) |
| `crates/rs_cam_viz/src/mcp_bridge.rs` | 1579-1582, 1604-1605, 1681, 1695-1737 | `PendingMcpCompute::ui_input` (counted in `awaiting_gui`); `parked_frame_age` (shared, the screenshot text does not change); `PendingUiInput` with `park_refusal` |
| `crates/rs_cam_viz/src/app/mcp/view.rs` | 1, 13, 19, 462-580 | the module doc; imports; `mcp_ui_input`, `feed_ui_input`, `pump_mcp_ui_input`, `finish_ui_input_pass` |
| `crates/rs_cam_viz/src/app/mcp.rs` | 621-625 | the dispatch arm `UiCommand::UiInput` |
| `crates/rs_cam_viz/src/mcp_server.rs` | 47-139, 2052-2065 | `ui_input_args` (the wire-to-egui conversion); the `#[tool(name = "ui_input")]` method |
| `crates/rs_cam_viz/src/controller/events/mod.rs` | 968 | ONE line: `\| UiCommand::UiInput(_)` beside `ScreenshotGui(_)`. This is the exception that the brief permits |
| `crates/rs_cam_viz/tests/snapshots/mcp_wire_surface.json` | +334 lines, 0 removed | the blessed `ui_input` schema |

## The wire shape

`{actions: [1..=16 objects tagged by "action"], settle_frames?: u8}`. The
variants are `move`, `click`, `drag`, `scroll`, `key`, `text` and `wait`.
Every object has `deny_unknown_fields`. Every enum and nested struct has
`#[schemars(inline)]`. The blessed snapshot diff has no `$defs` and no `$ref`.

Example 1: open the File menu, then photograph it.

```json
{"actions": [{"action": "click", "x": 18.0, "y": 10.0}], "settle_frames": 2}
```

Example 2: right-click a tree row with Ctrl held, wait, then close the menu.

```json
{"actions": [
  {"action": "click", "x": 120.0, "y": 240.0, "button": "right",
   "modifiers": {"ctrl": true}},
  {"action": "wait", "frames": 10},
  {"action": "key", "key": "escape"}
]}
```

The reply: `{ok, frames, actions_applied, screen {width, height},
pixels_per_point, pointer [x,y] | null, popup_open, wants_keyboard_input}`.

## Frame rules

- A click is three frames: move, then press, then release.
- A double click repeats the press frame and the release frame.
- A drag is press, then `DRAG_STEPS` = 6 moves, then release.
- egui 0.36 `RawInput` has no `modifiers` field. An action with modifiers
  starts with `Event::ModifiersChanged(m)`. One more frame after the action
  sends `ModifiersChanged(Modifiers::NONE)`.
- The sequence is done after `settle_frames` empty frames (default 2).
- The sequencer never emits `PointerGone`.
- Each step is emitted one time only. Only the end of a real pass
  (`draw_frame`) advances it. Thus an egui multi-pass frame, or the eframe
  logic-only path of a minimised window, does not repeat an event.

## Proofs

| Command | Result |
|---|---|
| `test -p rs_cam_mcp -q` | `test result: ok. 41 passed; 0 failed` and `ok. 0 passed` |
| `test -p rs_cam_viz -q --lib -- synthetic_input ui_command --test-threads 2` | `test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 728 filtered out` |
| `--test mcp_wire_surface_pin` (before the bless) | `FAILED. 1 passed; 1 failed` (snapshot mismatch, as expected) |
| `RS_CAM_UPDATE_WIRE_SNAPSHOT=1 ... --test mcp_wire_surface_pin` | the test wrote the snapshot (both arms fail by design while the variable is set) |
| `--test mcp_wire_surface_pin` (after the bless) | `test result: ok. 2 passed; 0 failed` |
| `--test command_surface_completeness` (before the bless) | `FAILED. 16 passed; 1 failed` ("UiInput ... wire name is absent from the WP2a snapshot") |
| `--test command_surface_completeness` (after the bless) | `test result: ok. 17 passed; 0 failed` |
| `--test mcp_authoring_surface` | `test result: ok. 9 passed; 0 failed` |
| `--test mcp_core_arm_describes_every_row` | `test result: ok. 5 passed; 0 failed` |
| `--test mcp_escape_hatches` | `test result: ok. 16 passed; 0 failed` |
| `clippy -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings` | exit 0, no warning from the workspace. The first run found `needless_pass_by_value` on `mcp_ui_input(args)`; the fix passes `&UiInputArgs` |
| `rustfmt --edition 2024 --check` on each viz file that I changed | clean |

The filter `ui_command` matches no extra lib test. The 9 tests are all in
`synthetic_input`.

### Injection

I put the press and the release of a click in ONE frame
(`push_action_frames`, the `Click` arm). Result: `FAILED. 7 passed; 2 failed`.
The failed tests are `a_click_moves_then_presses_then_releases_on_three_frames`
and `a_double_click_presses_and_releases_two_times`. I restored the file with
`command cp -f` from a copy outside the repository. `diff -q` shows no
difference. The two bare egui tests stay green under this injection: egui
0.36 accepts a press and a release in one frame as a click. Thus only the
frame-order tests hold the three-frame rule.

## Where the code differs from the design

- The reply has one extra key, `actions_applied`. A park refusal also names
  the number of actions that were applied before the stop.
- `popup_open` reads `ctx.any_popup_open()` at the end of the pass. The bare
  test shows that it agrees with `egui::Popup::is_any_open(ctx)`. Neither
  counts a tooltip; the tool description says so.
- Ctrl maps to `ctrl` and `command` (`mac_cmd` false), so that a shortcut on
  `Modifiers::COMMAND` sees Ctrl on Linux.

## Not done and open points

- `wait` and `settle_frames` count frames, not time. With no vsync a frame
  can be very short, so a tooltip can need more frames. The description says
  so.
- A minimised window: eframe keeps the events of the logic-only path in
  `pending_raw_input`. The emit-once rule prevents a repeat. The park refusal
  replies when no frame paints. No live test ran: the brief forbids a GUI
  start.
- `app/CLAUDE.md` and `app/mcp/CLAUDE.md` do not name `synthetic_input.rs`.
  The lead decides whether to add it to the file map.
- `FEATURE_CATALOG.md` and the visible-product docs are not updated.

## Files outside my list

- `crates/rs_cam_viz/src/controller/events/mod.rs`: the one permitted line.
- `crates/rs_cam_viz/tests/snapshots/mcp_wire_surface.json`: the bless.
- `rustfmt --check` on `crates/rs_cam_mcp/src/server.rs` reports two diffs,
  at line 15 (the import order of `PickRequest`) and line 5484 (an
  `assert!` layout). Both are outside my hunks and come from the committed
  file. I did not change them.
- The other dirty files under `crates/rs_cam_viz` (`app/simulation.rs`,
  `app/mcp/simulation.rs`, `compute/worker*`, `state/simulation.rs`,
  `controller/tests/`) belong to the other session. I did not touch them.
