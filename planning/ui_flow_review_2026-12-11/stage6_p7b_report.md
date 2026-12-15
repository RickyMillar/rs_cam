# Stage 6 P7b report: F20, the camera frames the work in the free area

Agent: rs-cam-implementer. Date: 2026-12-16. No commit. The process asks for
one advisor call before the first edit. This session has no advisor tool, so
no call occurred.

## What is built

- `render/camera.rs`: `FitFrame { aspect, free }` (the free rect in 0..1
  units, y down), `FitFrame::FULL`, `FitFrame::of(viewport, free)`.
  `OrbitCamera::frame_pose(min, max, frame)` replaces `fit_pose`. The old
  `extent * 1.8` rule is deleted.
- `state/camera.rs`:
  - `CameraState::frame(min, max, frame, how)` replaces `fit`.
  - `work_box(state)`: the stock box united with each visible model box, in
    the display frame of the active setup (`pin_view::active_display_setup`).
  - `frame_work(state, how)`: THE fit. It frames `work_box` in
    `viewport.free_rect`.
  - `frame_new_work(state, how)`: it clears `framed_since_load`, then calls
    `frame_work`. Load, import and new project call it.
  - `frame_first_result(state, how)`: the first-result rule.
  - `free_frame(ctx, viewport)`: the free rect of the frame.
  - `box_in_frame(camera, bbox, frame)`.
  - Deleted: `fit_to_first_model`, `first_model_bounds`, `fit_or_reset`,
    `CameraState::fit`.
- `state/viewport.rs`: `free_rect: FitFrame` (`FULL` at start) and
  `framed_since_load: bool`.
- `app/viewport.rs`: after the dock draws, the frame writes `free_rect` and
  runs `frame_first_result` (eased write).

## The formula

Let `t = tan(fov / 2)`, `r = |max - min| / 2` (the bounding sphere), and the
free rect `(x0, y0)-(x1, y1)` in 0..1 units:

- `hx = (x1 - x0) · t · aspect`, `hy = (y1 - y0) · t`
- `tx = (x0 + x1 - 1) · t · aspect`, `ty = (1 - y0 - y1) · t`

Perspective: a side plane of the free frustum at the tangent `s = |tc| + h`
lies `d · h / sqrt(1 + s²)` from the sphere centre. The sphere fits when this
is at least `r`, so `d = max over the axes of r · sqrt(1 + (|tc| + h)²) / h`.
With a centred free rect (`tc = 0`), this is `r / sin(atan h)`: the radius
over the sine of the limiting half angle.

Orthographic: `projection_matrix` shows `±d·t·aspect` by `±d·t`. The sphere
fits when `d = r / min(hx, hy)`.

Both: `target = c - d · (tx · right + ty · up)`. The box centre then falls
on the centre of the free rect. The yaw and the pitch do not change.

Hand case (`frame_pose_matches_the_hand_computed_distance_f20`): a box
40 × 40 × 20, so `r = 30`, `t = √2 - 1`:

- `FULL`: `d = 30 / sin(π/8)`, the target at the centre.
- Aspect 2, free (0,0)-(1,0.8): `d = 30 / (0.8 · sin(π/8))`. The shift along
  `up` is `d · 0.2 t`. The centre projects to (0.5, 0.4).
- The same frame in orthographic: `d = 30 / (0.8 t)`.

`FitFrame::FULL` has aspect 1. A fit at aspect 1 holds the box in every
viewport that is as wide as it is high or wider.

## The free rect per workspace

The free rect is the viewport rect minus the band from the top of the dock
area (`DOCK_AREA_ID`: the target line and the bar) or the legend area
(`LEGEND_AREA_ID`), the higher of the two, down to the bottom. The rule is
the same in each workspace; the band height changes with the bar.

- Setup, Toolpaths: the target line, the bar and, with chips, the legend.
- Simulation: the same, with the Simulation section in the bar. The
  Simulation timeline is an `egui::Panel::bottom("sim_transport")`. It does
  not overlay the viewport; `viewport_rect` already ends above it. So the
  free rect needs no timeline subtraction.
- Readiness: no bar; the target line only.

Deviations from the design text:

- The band starts at the legend top when the legend is higher than the dock.
  The legend sits on one line above the dock at the right.
- egui keeps the rect of an area that no longer draws. `free_frame` counts
  an area only when `Areas::is_visible` is true (drawn this frame or the
  last one).

## Call sites, old → new

| Site | Old | New |
|---|---|---|
| `app.rs` startup `if loaded_a_job` | `fit_to_first_model` | `frame_new_work` |
| `app.rs` `frame_selection_items` (Show me) | `camera.fit(bbox)` | `camera.frame(bbox, free_rect)` (own bounds) |
| `app.rs` `frame_model_items` (Show me) | `camera.fit(bbox)` | `camera.frame(bbox, free_rect)` (own bounds) |
| `app/input.rs` `ImportStl` Ok(Some) | `camera.fit(model bbox)` | `frame_new_work` |
| `app/input.rs` `ImportDialogConfirm` Ok(Some) | `camera.fit(model bbox)` | `frame_new_work` |
| `app/input.rs` `ImportDialogConfirm` Ok(None) | `fit_to_first_model` | `frame_new_work` |
| `app/input.rs` `ImportStep` Ok(Some) | `camera.fit(model bbox)` | `frame_new_work` |
| `app/input.rs` `RescaleModel` Ok(Some) | `camera.fit(model bbox)` | `frame_work` |
| `app/input.rs` `ResetView` | `fit_to_first_model` | `frame_work` |
| `app/input.rs` `FitSelection` | `fit_selection` | `fit_selection` (Some: `frame` with `free_rect`; None: `frame_work`) |
| `app/input.rs` `new_project` | `fit_to_first_model` | `frame_new_work` |
| `app/input.rs` `open_job_from_picked` | `fit_to_first_model` | `frame_new_work` |
| `app/mcp/project.rs` `load_project` | `fit_to_first_model` | `frame_new_work` |
| `app/mcp/commands.rs` `CommandId::AddModel` arm | no fit | `frame_new_work` (one added call, outside the owned list) |
| `state/camera.rs` `apply_camera_request` `fit: model` | `first_model_bbox` + `fit` | `work_box` + `frame(free_rect)`; the refusal with no model stays |
| `state/camera.rs` `apply_camera_request` `fit: selection` | `fit` | `frame(free_rect)` (own bounds) |

The MCP `set_ui_view camera.fit` reply keeps its shape. The `framed` box is
now the work box. `tests/snapshots/mcp_wire_surface.json` and the
description texts do not change (`mcp_wire_surface_pin` passes).

Mechanical edits `fit_pose(min, max)` → `frame_pose(min, max, FitFrame::FULL)`
(test camera set-ups; each test stays green with no tolerance change):

- `src/app/mcp/commands/selection.rs`, `src/controller/tests/selection.rs`
- `tests/pick_mode_picks_by_kind_p4_5.rs`, `tests/an_arc_move_draws_on_its_arc_r_arc.rs`,
  `tests/a_click_picks_the_drawn_item_p2_6.rs`, `tests/a_box_picks_every_item_it_holds_sel4.rs`,
  `tests/the_tab_editor_writes_one_step_per_act_p4_6.rs`, `tests/pin_editor_and_viewport_p7.rs`,
  `tests/a_box_selects_visible_items_only_sel5.rs`

## The first-result rule

`ViewportState::framed_since_load` is the one bool. `frame_new_work` clears
it (load, import, new project). Each frame, `frame_first_result`:

1. returns when the bool is set;
2. waits while no toolpath result exists;
3. sets the bool, then frames the work only when a result box (in the
   display frame) is not inside the free rect at the present camera.

After step 3 no result moves the camera until the next load or import.
`a_second_result_does_not_move_the_camera_e6` proves it.

## Moved pins and texts

- `a_view_preset_gives_one_view_by_key_and_by_mcp_cam9.rs`
  `fit_model_is_reset_view_cam9`: framed max `[40, 30, 5]` → `[50, 40, 10]`.
  Why: the framed box is now the work box. The builder fits the stock to the
  model with padding 5 (`StockConfig::update_from_bbox`): 40 + 10 = 50,
  30 + 10 = 40, 5 + 5 = 10, from the display origin. Imports and the module
  doc: `fit_to_first_model` → `frame_work`.
- `state/camera.rs` unit test `the_camera_state_has_one_write_door_c2`:
  `fit`/`fit_pose` → `frame`/`frame_pose(FULL)`. The `fit_or_reset(None)`
  arm is deleted with the function.
- `workspace_menu_complete_g_wsmenu.rs`: the load routes look for
  `frame_new_work(`; the Reset View arm looks for
  `crate::state::camera::frame_work(`.
- `open_guard_asks_before_discarding_g_openguard.rs`: the forbidden name
  `fit_to_first_model` → `frame_new_work`.

## Breaks

- `OrbitCamera::fit_pose`, `CameraState::fit`, `CameraState::fit_or_reset`,
  `state::camera::fit_to_first_model` and `first_model_bounds` are deleted.
- Reset View, `fit: model` and every load and import frame the stock and the
  models, not the first model only. An import with no viewport (MCP before
  the first frame) frames with `FitFrame::FULL`.
- An MCP `import_model` now moves the camera.

## Injections

- `distance = extent * 1.8` put back in `frame_pose` (the target shift
  kept): `the_work_is_framed_in_the_free_area_e6` red. First failure:
  "Setup Perspective 480x700: the corner [100.0, 0.0, 0.0] projects to
  (-82.96617, 345.28482), outside 0..480 x 0..609". The file was restored
  with `command cp -f` and `cmp` showed it equal. Then green.

## Gates

- e6: `test result: ok. 3 passed` (also after the lint header).
- One batch run: sel4 ok 7; sel5 ok 6; cam4 ok 7; p2_6 ok 4; cam9 FAILED 5/1
  (the pin above), then after the move `ok. 6 passed`; r_arc ok 2; r5 ok 4;
  `mcp_wire_surface_pin` ok 2; g_openguard ok 8; p4_5 ok 14; p7 ok 5;
  g_vpstate ok 23; p4_6 ok 6; g_vpdock ok 12; e6 ok 3; wp27 ok 13;
  g_wsmenu ok 10.
- `cargo test -p rs_cam_viz -q --lib`: `test result: ok. 748 passed; 0
  failed; 2 ignored` (one run; the known flake did not hang).
- `clippy -p rs_cam_viz --all-targets -- -D warnings`: clean (exit 0).
- `rustfmt --edition 2024 --check`: clean on every changed file.

## Not done / open points

- The F23 bullets of §2.7, O1 and O2: not touched (`reach_map` default,
  `state/pick.rs`, `engage_pick_for_focus`, the pick call of
  `switch_workspace`).
- `crates/rs_cam_viz/src/render/CLAUDE.md` still names `fit_pose` in its file
  map. That file is not mine; the lead must change it to `frame_pose`,
  `FitFrame`.
- No screenshot of the live GUI: the agent does not run `rs_cam_gui`.
- Initialiser audit: `ViewportState::new()` is the only initialiser
  (`state/mod.rs:585`). No struct literal exists. Project IO, the setup
  sheet and MCP do not read or write the two new fields.
- `frame_first_result` frames the WORK box, not the result box. A result
  outside the stock (a far retract) can stay partly out of view.

## Lead closure (2026-12-16)

- The agent's gate list missed `overlays_registry`:
  `every_viewport_flag_has_exactly_one_registry_row` was red, because a
  `pub bool` of `ViewportState` is an overlay flag with a registry row and
  `framed_since_load` is not one.
- Fix (a deviation from design §2.7, which named `ViewportState`): the
  free rect and the first-result flag are camera state. They moved to
  `CameraState` (private fields; doors `free_frame`, `set_free_frame`,
  `first_result_framed`). The sentry holds with no exception.
- `render/CLAUDE.md` names `frame_pose`.
- Gates after these edits: 100 test files green (the P7b list, every
  source-scan file), viz `--lib` 748 passed, clippy on viz and mcp clean.
