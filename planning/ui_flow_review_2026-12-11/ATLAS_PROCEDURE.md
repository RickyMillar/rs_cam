# Capture atlas procedure (Stage 0)

The atlas is a folder of screenshots: one per menu, drop-down list,
drawer and tab of the GUI. An agent makes it with three MCP tools:
`get_ui_widgets`, `ui_input` and `screenshot_gui`. Type no coordinate by
hand. Each click point is the centre of a rect from `get_ui_widgets`.

## Before you start

1. Make sure that the running `rs_cam_gui` is built from HEAD
   (`gui_status`; else rebuild release and `gui_restart`).
2. Load the project for the atlas (`load_project`), so the rails and the
   inspector have rows to show.
3. Make the folder `planning/ui_flow_review_2026-12-11/atlas/<date>/`.

## The reply of `get_ui_widgets`

- `screen {width, height}` and every `rect` `[x0, y0, x1, y1]` are in
  logical points, the unit of `ui_input`. A screenshot pixel is a point
  times `pixels_per_point`.
- The reply reads the LAST painted frame. After a `ui_input`, let it
  settle (`settle_frames`, default 2) before you read again.
- `kind`: `menu`, `menu_item`, `tab`, `dropdown`, `dropdown_item`,
  `drawer`, `button`, `row`, `row_menu`, `segmented`, `field`, `modal`.
- `open` is `true` or `false` on a menu, a drop-down list, a drawer and a
  modal. An item of a popup is in the reply only while the popup is open.
- `truncated: true` means the list stops at the cap. Filter with `kind`
  or `id_prefix` and read again.
- An id that repeats in one frame takes a suffix `#2`, `#3`.

## The loop, for each workspace

1. `set_ui_view` to the workspace, or click `tab.workspace.<key>`.
2. `get_ui_widgets`. Save the reply as `<folder>/<workspace>.json`.
3. `screenshot_gui` to `<folder>/<workspace>.png`.
4. For each widget with kind `menu`, `dropdown`, `row_menu` or `drawer`:
   1. `ui_input` with one `click` at the rect centre:
      `x = (x0 + x1) / 2`, `y = (y0 + y1) / 2`.
   2. `get_ui_widgets` with `id_prefix: "<id>."`. The reply lists the
      items. Save it as `<folder>/<id>.json`.
   3. `screenshot_gui` to `<folder>/<id>.png`.
   4. For each item of kind `menu` (a submenu), do steps 1 to 3 again.
   5. Close the popup (see the Escape rule). Close a drawer with a
      second click on its header.
   6. `get_ui_widgets` again. Check that `open` is `false`.
5. For each widget with kind `tab`: click it, then `screenshot_gui` to
   `<folder>/<id>.png`. The inspector tabs need a selected toolpath.
6. For each widget with kind `modal` that a menu item opened: capture it,
   then close it with Escape.

## The Escape rule

- In every workspace except Simulation, Escape closes the open popup.
- In Simulation, Escape also switches the workspace to Toolpaths.
  `app/input.rs` `handle_simulation_shortcuts` reads
  `key_pressed(Escape)` and sends `SwitchWorkspace(Toolpaths)`. Verify
  this with `rg -n "Key::Escape" crates/rs_cam_viz/src/app/input.rs`
  before a run; a later stage can change it.
- In Simulation, close a popup with a second click on its opener. Then
  check that `workspace` in the reply is still `simulation`.
- A text field takes Escape first. Click outside the field first.

## File names

- The file name is the widget id, for example `menu.file.png`,
  `rail.setup.tools.0.more.png`, `inspector.tab.passes.png`.
- Replace `#` with `_` in a file name (`dock.more_2.png`).
- A row id holds its index (`rail.toolpaths.3`). Name the project in the
  folder note, so that the index has a meaning.
- One JSON reply sits next to each PNG with the same name.

## Not in the atlas yet

Right-click context menus, the obstacle form, the feeds Suggest card,
the vendor data window and some raw selectable buttons record no id.
`stage0_report.md` lists them.
