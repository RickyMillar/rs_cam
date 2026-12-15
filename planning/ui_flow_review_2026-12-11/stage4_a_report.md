# Stage 4 agent A report: P6 (scroll bars) and P1 (rail rows)

HEAD `f3046ae6d`. No commit. Design: `STAGE4_DESIGN.md` §2.1, §2.6, §3, §4.

## P6: scroll bars

- `ui/tokens.rs` `apply_to_style` sets `style.spacing.scroll` to
  `ScrollStyle::floating()` with the two dormant opacities of
  `ScrollStyle::thin()`. The code types no number.
- New lib test `ui::tokens::tests::scroll_bars_show_at_rest_s4`. It asserts
  a dormant handle and track opacity above 0, and `floating`,
  `bar_width` and `floating_allocated_width` equal to `floating()`. A
  non-vacuity assert checks that the egui `floating()` hides the bar.
- Break: none.

## P1: rail rows (`ui/setup_panel.rs`)

- `resource_row` loses `has_resources` and `menu`. It takes
  `tree: Option<bool>`: `Some(open)` for a row with a tree, `None` for
  Stock and Machine. The row records `tree` as its `open` state.
- New private fn `tree_mark` paints
  `egui::collapsing_header::paint_default_icon(ui, openness, &response)`
  (signature checked: `collapsing_header.rs:336`) in a square of
  `spacing().icon_width`. `openness` is 1.0 when the selection opens the
  tree, else 0.0. No new flag.
- New private fn `add_line(ui, id, label) -> Response`: `ui.button` plus
  `automation::record_as` (`Button`). It draws "+ Import model" (last
  line of the open Models tree) and "+ Add setup".
- New private fn `add_tool_line`: one `automation::menu_button` with local
  `add` under the scope `rail.setup.tools`. It holds `ToolType::ALL`, a
  separator and "From library" (only when a library exists), a separator
  and "Manage library…".
- Deleted: `CHEVRON`, `ELLIPSIS`, the Tools "…" menu, the hover text
  "Add a setup", the `automation::Scope` of `resource_row` (only the menu
  used it).
- `src/mcp_server.rs`: the example id `rail.setup.tools.more` becomes
  `rail.setup.tools.add`. The `open` text of `get_ui_widgets` adds "a rail
  row with a tree", because a tree row now records `open`. The snapshot
  `mcp_wire_surface.json` does not hold this text; `mcp_wire_surface_pin`
  is green with no regeneration.

### One owner of the "+" look (finding)

The "+ Add toolpath" control of `toolpath_panel.rs:1339` is
`automation::menu_button`. egui draws a menu button with
`Button::new` (`containers/menu.rs:297`), the same widget as `ui.button`.
So "+ Add tool" uses the same door as "+ Add toolpath", and `add_line` gives
the same look for the two plain lines. One helper cannot serve both: a menu
line needs the menu door, and `add_line` returns a `Response` (design §2.1).

### Automation ids

- Gone: `rail.setup.tools.more` (and its items
  `rail.setup.tools.more.*`), `rail.setup.tools.more.add_tool`.
- New: `rail.setup.models.import` (button, "+ Import model"),
  `rail.setup.tools.add` (menu, "+ Add tool"), items under
  `rail.setup.tools.add.*`.
- Changed: `rail.setup.add_setup` label "+" → "+ Add setup".
  `rail.setup.models` and `rail.setup.tools` record `open` true or false
  (was null) while their list has items.

## Deviations from the design

1. A row without a tree keeps an empty mark square. Reason: the eye of
   Stock and the eye of Models stay in one column. The square paints
   nothing, so Stock and Machine still "draw no mark".
2. An EMPTY Models or Tools list has no tree (`tree = None`): no triangle
   and no `open` record. Reason: a click on the empty row opens the file
   dialog or the library (Q10, L7), so a triangle would promise a tree that
   never opens.
3. The sentry has a fourth test, `the_add_setup_line_adds_a_setup` (a click
   sends `AppEvent::AddSetup`).
4. `no_rail_row_has_a_more_menu` does not refuse every `.more` id. The kit
   `RowMenu` of a list row (`rail.setup.models.0.more`,
   `rail.setup.setup.0.more`) stays (Stage 2). The test refuses
   `<resource row>.more` and any rail row menu whose owner is not an
   indexed list row; it counts at least 3 row menus as the anchor.
5. The advisor tool is not available to this agent; no advisor call.

## Test edits

- `the_setup_rail_is_one_weight_dc4.rs`: the menu and chevron arms go.
  New asserts: no `CHEVRON`, `ELLIPSIS`, `\u{203A}` in the code; 
  `resource_row` calls `tree_mark(ui, tree)` and no `menu_button(`;
  `tree_mark` calls `paint_default_icon(`. Comments are stripped by the
  existing `panel_source`.
- `rail_row_menus_stage2.rs:509`: allowed list `["", "", "", "more"]` →
  `["add", "", ""]`.
- New `tests/the_setup_rail_rows_are_one_shape_s4.rs` (4 tests).

## Injections (each restored with `command cp -f`, then `cmp` equal)

| # | Change | Result |
|---|---|---|
| 5 | delete the `style.spacing.scroll` statement | `scroll_bars_show_at_rest_s4` red (`tokens.rs:891`) |
| 1 | `rail.setup.add_setup` label back to "+" | `each_add_line_names_its_action` red (s4:174), 3 others green |
| 2 | Stock row `tree: Some(false)` | `a_row_with_a_tree_turns_its_mark` red (s4:152), 3 others green |

## Gates (all after the last code edit)

- `scroll_bars_show_at_rest_s4`: 1 passed.
- the_setup_rail_rows_are_one_shape_s4 4; the_setup_rail_is_one_weight_dc4
  6; rail_row_menus_stage2 7; every_object_has_one_eye_e6 6;
  file_dialogs_run_off_the_frame_f218 3;
  the_viewport_dock_reaches_every_option_g_vpdock 12;
  the_toolpath_card_is_five_elements_dc1 6;
  every_side_panel_fits_its_width_g_panelfit 4 (2 ignored);
  setup_deletion_routes_wp28 3; panels_read_the_token_module_up1 10;
  component_contracts_up2 27; mcp_wire_surface_pin 2;
  the_inspector_text_is_bounded_ic1 7; command_surface_completeness 17;
  ui_string_hygiene 2. All passed.
- `grep -rl` extra files (they name `add_setup` of the core builder or
  `setup_panel`): pin_wizard_apply_cancel_r4 4,
  the_menus_read_one_action_table_s3 4, the_pocket_open_paths_row_p6_7 2,
  pin_editor_and_viewport_p7 5, pin_section_fixes_in_place_r2 4,
  export_parity_core_vs_gui_p0 3. All passed.
- `cargo test -p rs_cam_viz -q --lib`: 749 passed, 2 ignored (no hang).
- `cargo test -p rs_cam_mcp -q`: 42 passed, doc 0.
- `clippy -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`: clean.
- `rustfmt --edition 2024 --check` on the six files: clean.

## Breaks

- P1: ids gone and new as listed above. Label "+" → "+ Add setup". The
  hover text "Add a setup" is gone. The "Add tool" submenu level is gone:
  the tool types are items of "+ Add tool" itself. MCP text
  `mcp_server.rs:638`.
- P6: none.

## Not done

- The captures of §3 (P6 step 2, P1 step 5). The agent does not start the
  GUI. The lead takes them.
- No egui harness assert on the painted triangle shape itself; the sentry
  reads the `open` record, which the same `tree` value drives.
- Parts P2 to P5 (other agents).

## Lead closure (2026-12-16)

- Ruling L9: an empty Models or Tools list shows its "+" line at once
  (`setup_panel.rs`, two conditions). New test
  `an_empty_list_shows_its_add_line`; injection (the Tools condition put
  back): red, "the rail records no `rail.setup.tools.add`"; restored.
- Lead gates after the edit: 101 test files green (every source-scan file
  of viz and the part tests), viz `--lib` 749 passed, clippy on viz and
  mcp clean, release build from this tree.
- Captures: `s4_a_setup_empty.png` (a new project),
  `s4_a_setup_tools_open.png` (the dome fixture, Tools open; the inspector
  scroll bar shows at rest).
- Seen and not in this part: a new project shows the stock as
  "100 × 100 × 0 mm"; the GUI starts in the Toolpaths workspace on a new
  project while the guide says "Import a model".
