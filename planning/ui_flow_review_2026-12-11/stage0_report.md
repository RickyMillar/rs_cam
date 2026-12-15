# Stage 0 report: the capture atlas instrument

Implementer report, 2026-12-12. Nothing is committed. FIX_PLAN Stage 0.

## What I built

- A new read-only MCP tool `get_ui_widgets` (row `UiQuery::GetUiWidgets`,
  GUI Skip, MCP Reached, CLI Skip). The reply holds `screen {width,
  height}`, `pixels_per_point`, `workspace`, `total`, `truncated` and
  `widgets` (`id`, `label`, `kind`, `rect [x0,y0,x1,y1]` in logical
  points, `enabled`, `open`). The reply reads the LAST painted frame.
  Filters: `kind` and `id_prefix`. The cap is
  `response::MAX_UI_WIDGETS` = `MAX_RESPONSE_BYTES / 32 /
  UI_WIDGET_ROW_BYTES` = 1024 (derivation in the doc comment).
  Feature token: `ui_widgets`.
- `ui/automation.rs`: `WidgetKind` (12 kinds), `UiWidgetState { label,
  kind, rect, enabled, open, order }`, a two-slot store (current and
  last frame; `begin_frame` moves current to last), the scope guard
  `Scope`, the field guard `FieldLabel`, and the doors `record`,
  `record_as`, `record_in`, `record_field`, `Recorded`,
  `menu_button`, `combo`, `selectable_value`, `selectable_label`,
  `drawer`, `modal`. A repeated id in one frame takes `#2`, `#3`.
- `planning/ui_flow_review_2026-12-11/ATLAS_PROCEDURE.md` (76 lines).

## Files and line ranges (new side of the diff)

- `crates/rs_cam_mcp/src/response.rs` 52-63; `server.rs` 1095-1140,
  4454-4457, 4560, 5176-5221.
- `crates/rs_cam_viz/src/ui_command.rs` 355-363, 812-819;
  `mcp_server.rs` 20-22, 30-31, 47-67, 636-654; `app/mcp.rs` 708-712;
  `app/mcp/view.rs` 991-1036.
- `crates/rs_cam_viz/src/ui/automation.rs` (rewritten),
  `ui/automation/tests.rs` (new).
- Shared components: `components/tab_strip.rs`, `choice_row.rs`,
  `prop_row.rs` 463-474, `section.rs`, `data_table.rs` 724-731,
  769-776, 794-801.
- Chrome and rails: `menu_bar.rs`, `workspace_bar.rs` 139-146,
  `setup_panel.rs`, `toolpath_panel.rs`, `sim_op_list.rs`,
  `viewport_overlay.rs` 305-307, 336-343, 500, `overlays/panel.rs`.
- Inspector: `properties/mod.rs` 265-267 (one statement only),
  `properties/toolpath_panel.rs` 233-235, `properties/tab_badges.rs`,
  `sim_diagnostics.rs` 80, 2516-2580, 2591-2660.
- Raw sites: see the table below.
- Modals: `machine_library_modal.rs`, `export_wizard.rs`,
  `shortcuts_window.rs`, `sim_trace_modal.rs`, `preflight.rs`,
  `pin_wizard.rs`, `setup_deletion_modal.rs`, `import_modal.rs`,
  `generation_resolution_modal.rs`, `load_refusal_modal.rs`,
  `multitool_planner.rs`, `tool_library_modal.rs`, `readiness_panel.rs`,
  `preferences.rs`.
- Wire snapshot `crates/rs_cam_viz/tests/snapshots/mcp_wire_surface.json`
  (+92 lines, the new tool only). `FEATURE_CATALOG.md` line 234.
  `crates/rs_cam_viz/src/ui/CLAUDE.md` line 15 (3854 characters).

## The id scheme

An id is `<scope>.<local>`. The local part is the slug of the label
(lower-case ASCII letters and digits, `_` for each other run) unless the
site names it. A popup item has the id of its opener as the scope.

| Area | Ids |
|---|---|
| Menu bar | `menu.file`, `menu.edit`, `menu.toolpath`, `menu.tools`, `menu.workspace`, `menu.simulation`, `menu.view`, `menu.help` (kind `menu`) |
| File items | `menu.file.import_stl`, `.import_svg`, `.import_dxf`, `.import_step`, `.open_job_ctrl_o`, `.save_job`, `.export_g_code`, `.direct_export_skip_wizard` (submenu: `.all_toolpaths`, `.combined_m0_pauses`), `.export_setup_sheet`, `.export_svg_preview`, `.preferences`, `.quit` |
| Other items | `menu.edit.undo/redo/delete_selected`; `menu.toolpath.generate_all/plan_multi_tool_finishing`; `menu.tools.tool_library`; `menu.simulation.run_simulation/reset_simulation/check_holder_clearance`; `menu.view.reset_view/fit_selection/top/front/right/bottom/back/left/isometric`; `menu.help.keyboard_shortcuts`; `menu.workspace.*` items |
| Workspace tabs | `tab.workspace.<wire_key>` (setup, toolpaths, simulation, readiness) |
| Setup rail | `rail.setup.setup.<i>` (row), `rail.setup.add_setup`, `rail.setup.models.<i>`, `rail.setup.tools.<i>` (rows), `rail.setup.<row>.more` (row_menu, items under it), the Tools menu `…add_tool`, `…from_library`, `…<library>` and its tool items, `…manage_library` |
| Toolpaths rail | `rail.toolpaths.<i>` (row), `rail.toolpaths.<i>.more` (row_menu: `generate`, `duplicate`, `move_up`, `move_down`, `delete`, `inspect_in_simulation`, the enable item), `rail.toolpaths.add` (menu; one item per op), `rail.toolpaths.setup.<n>.more`, `rail.toolpaths.setup.<n>.add`, the move visibility items |
| Simulation rail | `rail.sim.setup_run` (drawer), `rail.sim.<i>` (row), `rail.sim.<i>.more` (row_menu) |
| Inspector | `inspector.tab.<tab>` (geometry, passes, heights, linking), `inspector.tab.more` and `inspector.tab.more.<tab>`; fields `<tab>.<field>` (for example `linking.entry_style`); outside a toolpath the scope is the focus kind (`setup.face_up`, `tool.type`, `stock.material`, `machine.collet`) |
| Simulation inspector | `sim.inspector.tab.<tab>` (metrics, warnings, navigate, project) |
| Dock | `dock.<row id>`, `dock.display_mode.<mode>`, `dock.stock_display.<mode>`, `dock.more` (menu), `dock.more.<row id>`; the catalogue `catalogue.<row id>` |
| Drawers | `<scope>.<slug of title>` with `open` |
| Modals | `modal.<slug>`: `machine_library`, `export_wizard`, `keyboard_shortcuts`, `sim_trace`, `export_readiness`, `pin_setup`, `compute_rest_confirm`, `all_viewport_options`, `remove_setup_confirm`, `import_drawing_dialog`, `generation_resolution_confirm`, `load_refusal`, `plan_multi_tool_finishing`, `tool_library`, `feeds_speeds_all_toolpaths`, `preferences` |
| Wizards | `wizard.export.step.<title>` (tab), `wizard.export.back/next/cancel`; `wizard.pins.step.<title>`, `wizard.pins.back/next/apply/cancel`; wizard bodies take the scope `wizard.export`, `planner`, `tool_library`, `import` |

The old ids `overlay_collision_check`, `viewport_catalogue` and
`overlay_cancel_all` stay; the controller smoke tests read them.

## Raw egui sites with a record at the site

ComboBox (kind `dropdown`, through `automation::combo`; the items
through the `selectable_*` wrappers):

| File | Line (new) | Label |
|---|---|---|
| `export_wizard.rs` | 144, 342, 392, 608, 884 | Controller, WCS, Units, Tool change, Preset |
| `properties/toolpath_panel/tabs/geometry.rs` | 94, 210, 315, 503 | field label of the row |
| `properties/setup.rs` | 65, 133, 191 | Face Up, XY Method, Z Method |
| `properties/model_sim_panels.rs` | 153 | Import as |
| `properties/post.rs` | 17 | Format |
| `properties/tab_badges.rs` | 332 | field label (Tool) |
| `properties/linking_dressup.rs` | 281, 880 | field label |
| `properties/tool.rs` | 180, 322, 344 | Type, Material, Cut Dir |
| `properties/machine_panel.rs` | 47, 141, 270 | Import from library, Preset, Collet |
| `properties/stock_changes.rs` | 546 | Model |
| `tool_library_modal.rs` | 438 | Move to |
| `import_modal.rs` | 93 | Scale |
| `properties/operations/mod.rs` | 260, 815 | field label |
| `multitool_planner.rs` | 198, 256 | Strategy, Feeds |

menu_button (through `automation::menu_button`): `properties/stock.rs`
334 (`stock.material`, kind `dropdown`), 350, 370, 415 (submenus).

CollapsingHeader (through `automation::drawer`): `properties/tool.rs`
517 (Shank), `properties/machine_panel.rs` 310 (Rigidity), 359 (Head),
`properties/operations/boundary_2d.rs` 514 (Tabs),
`multitool_planner.rs` 439 (Advanced), `sim_diagnostics.rs` 2516
(Generator item), 2591 (Generation trace), `sim_op_list.rs` 96
(Setup & run). The shared `section.rs` and `data_table.rs` drawers
record in the component.

## Injections

| Injection | Result |
|---|---|
| (a) `begin_frame` clears `current` and does not move it to `last` | RED: `begin_frame_keeps_the_last_whole_frame` panicked (tests.rs:147); 2 passed, 1 failed |
| (b) `menu_button` records nothing | RED: the menu test (tests.rs:73) and the last-frame test (tests.rs:142) panicked; 1 passed, 2 failed |

Each file went back with `command cp -f` from a copy outside the
repository; `cmp` showed it the same. Then green (below).

## Proof

Each command ran through `CARGO_LANE_SLOTS=1 timeout .. scripts/cargo_lane.sh`.

| Command | Result |
|---|---|
| `test -p rs_cam_viz --lib -- ui::automation` | `test result: ok. 3 passed; 0 failed` (again after the last edit) |
| `test -p rs_cam_mcp -q` | `test result: ok. 42 passed; 0 failed` (the new `get_ui_widgets_param_deserializes` included) |
| `--test mcp_wire_surface_pin` before the bless | FAILED: "added to the wire: [\"get_ui_widgets\"]" (108 vs 107 tools) |
| the same with `RS_CAM_UPDATE_WIRE_SNAPSHOT=1` | wrote the snapshot (the test fails by design on that run) |
| the same again, no variable | `test result: ok. 2 passed; 0 failed` |
| `--test mcp_authoring_surface` | `test result: ok. 9 passed; 0 failed` |
| `--test mcp_core_arm_describes_every_row` | `test result: ok. 5 passed; 0 failed` |
| `--test mcp_escape_hatches` | `test result: ok. 16 passed; 0 failed` |
| `--test command_surface_completeness` | `test result: ok. 17 passed; 0 failed` |
| `--test component_contracts_up2` | `test result: ok. 23 passed; 0 failed` |
| `--test the_sim_inspector_is_tabbed_ic3` | `test result: ok. 6 passed; 0 failed` |
| `test -p rs_cam_viz --lib` (all) | `test result: FAILED. 738 passed; 1 failed; 2 ignored` |
| `clippy -p rs_cam_viz -p rs_cam_mcp --all-targets --keep-going -- -D warnings` | my files clean; 3 foreign test targets fail |
| `rustfmt --check` (2024 viz, 2021 mcp) on each file I changed | clean |

The one lib failure: `ui::properties::tests::the_strategy_row_carries_the_suggest_chip_g_d`
(tests.rs:1774, "one chip, no write", left `(0, ContourParallel)`,
right `(1, ContourParallel)`). The test counts the ⚡ Suggest chip of
the Strategy row. The chip is in `components/suggest.rs` and
`operations/surface_3d.rs`. The other implementer has both files dirty
(the Suggest card work), and I did not change them. The lead should
run the test on the tree without that work to confirm the owner.

The clippy failures are in three new untracked test files of other
sessions: `the_obstacle_form_adds_on_apply_only_m10.rs` (7),
`a_bottom_face_into_the_dome_is_to_act_on_s1c.rs` (3),
`a_suggest_button_states_its_value_m14.rs` (1). The lib, the lib tests
and every other target pass clippy.

## Breaks

- `automation::record` takes `&str` for the id.
- `UiWidgetState` gains `kind`, `open` and `order`.
- `TabStrip` gains the builder `.automation(prefix)`; `more_menu` takes
  the prefix.
- `setup_panel::draw_setup_card` takes an `index`.
- No wire shape breaks: `get_ui_widgets` is a new tool.

## Notes

- rustfmt formats the child modules of a file. I ran
  `rustfmt --edition 2024` once on `ui/properties/mod.rs` and
  `app/mcp.rs`; `git status` after it showed no new foreign file. After
  that I used `--check` on files with children and changed nothing in
  `obstacles.rs` or `panel_apply.rs`.
- `operations/mod.rs` has no child module declared in the file; I
  formatted it.

## Not done (left for later)

- The obstacle form (`properties/obstacles.rs`, `draw_obstacle_list`,
  `draw_obstacle_selection`) and the feeds Suggest card: another
  implementer owns them.
- `ui/feeds/vendor.rs` (vendor data window) and the feeds ComboBox
  sites: not touched, to stay clear of the feeds work.
- Raw `egui::Button::selectable` items inside a combo:
  `geometry.rs` 367, 405, 518; `operations/mod.rs` 266, 277, 835. The
  combo records; its items do not.
- The right-click context menus of the rails.
- The close button of an egui `Window` title bar: egui draws it
  inside `Window::show`; the record gives the whole window rect. The
  procedure closes a modal with Escape.
- The test combo in `components/prop_row.rs` 737 (test code).
