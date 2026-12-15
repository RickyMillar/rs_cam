# Stage 6 P6 report: the dock, and More, the catalogue and the context rail go

Date: 2026-12-16. Author: implementer agent. Nothing is committed.

## 1. The dock per workspace

| Workspace | Dock bar, left to right |
|---|---|
| Setup, Toolpaths | Look (only when a model has a mesh), Stock, Grid, Guides ▾ |
| Simulation | Stock, Grid, Guides ▾, then the simulation block: Simulated stock + opacity field, Stock colour (Solid / …), Tool deflection, Generator steps, child "Active step" |
| Readiness | The target line only |

- Guides ▾ is a `menu_button` with the 9 `GUIDES_ROWS`. The ids are `dock.guides.<id>`.
- Each dock control works. A reason shows only as a hover (`row_hover`), never as a second line.
- `DOCK_STACK_MAX_HEIGHT_FRACTION` stays 0.6.
- `viewport_overlay::draw(ui, state, events, rect)` has no lanes argument now.

## 2. Deleted surfaces and symbols

- The "More" popover: `OverlayState::{more_open, toggle_more, close_more}`.
- The "All viewport options" catalogue window: `OverlayState::{open, catalogue_query, catalogue_filter}`, `CatalogueFilter`, `panel::draw_catalogue` and its helpers `RowControl`, `draw_row`, `state_line`, `draw_reason`, `computing_line`, `compute_buttons`, `recovery_button`.
- The context rail: `ui/overlays/context_rail.rs` (whole file).
- `registry::context_rows_ready` (P7 file; no caller after the deletion).
- `setup_panel::{MODEL_EYE_SHOWN, MODEL_EYE_HIDDEN}` (no use).
- The dock "Paths" group and its Cancel and Collision check buttons.
- Escape now closes `rest_confirm`, then `legend_open`. `escape_closes_a_viewport_surface` has no focus check.

## 3. The home of each of the 41 ids

| Home | Count | Ids |
|---|---|---|
| Eye | 6 | model, stock_box, stock_solid, obstacles, alignment_pins, all_toolpaths |
| Legend | 12 | cutting_moves, rapids, entry_markers, tool_profile_ghost, 4 span rows, 3 move_colour, collisions |
| Inspector map row | 5 | reach_map, rest_heatmap, area_regions, tier_map, pin_ghost |
| Simulation dock | 7 | the simulation block rows |
| Dock | 1 | grid |
| Guides ▾ | 9 | `GUIDES_ROWS` |
| Menu | 1 | orientation_gizmo |

Every id also has its View ▸ Display item. `each_id_has_one_primary_home` holds the table. The source anchors rise from 24 to 40.

## 4. The lead items

1. **Span chips.** The Moves popover draws the four span rows as one wrapped line of switch chips under the Palette colour. Each chip is a swatch plus the short name. The key no longer repeats the span words: the span entries left `category_entries(Moves)`. The ids stay `legend.moves.span_*`.
2. **The cut key row.** Cause: an egui `Area` gives its content the area rect of the last frame. In the first frame that rect is `Spacing::default_area_size` (600 x 400). The `ScrollArea` takes at most that height. A popover taller than 400 pt, or taller than the last popover, cut its last row. Fix: `ui.set_max_height(max_height)` in `legend_rail::draw_popover`. All chip popovers use this path. A first attempt (`add_space`) stayed green under its injection and is removed.

## 5. Visible changes (before → after)

- Dock: Scene/Paths groups + "More" → the bar in §1.
- "All viewport options" window → gone. View ▸ Display lists each row.
- Context rail chips → gone.
- "Cancel all jobs" in the dock → in the status bar while a lane is active (id `overlay_cancel_all`).
- Collision check button in the dock → gone; the legend Collisions chip and the Recovery action reach it.
- Moves popover: four span key rows → one line of span chips.
- Tall chip popovers: last row cut → full popover.

## 6. Ids

- Added: `dock.guides`, `dock.guides.<id>`, `dock.stock_colour.*` (label "Stock colour", per E5; the design said "Colour"), `dock.stock_opacity` (Field), `dock.simulated_stock`, `dock.tool_deflection`, `dock.generator_steps`, `dock.active_step_highlight`.
- Moved: `overlay_cancel_all` → the status bar. `legend.moves.span_*` → chips.
- Removed: `dock.more*`, the catalogue row, search and filter ids, the context rail chip ids, `overlay_collision_check`, and the dock bar `cutting_moves`, `rapids`, `collisions`.

## 7. Moved and deleted pins

| Pin | Old | New | Why |
|---|---|---|---|
| vpdock HOMES anchors (grid, SimDock, Guides) | none | `Some((DOCK, "\"<id>\""))`; anchors 24 → 40 | The homes now exist |
| overlays_registry `the_retired_controls_have_no_second_home` | `fn catalogue_line(`, `overlays.open` toggle, `overlay_collision_check` | dock code holds `fn guides_menu(` and no "catalogue" or "more_open" | The catalogue is gone |
| overlays_registry `the_viewport_keeps_a_minimum_width` | `draw(ui, state, &lane_snapshots, events, rect)` + `draw_catalogue(` | `viewport_overlay::draw(ui, state, events, rect)` | No lanes, no catalogue |
| wp27 `ur5_has_no_isolate_routes` anchor | `show_all_toolpaths` | `DOCK_AREA_ID` | The Paths group left the dock; the eye is in `toolpath_panel.rs` |
| smoke `overlay_collision_check` | `overlay_collision_check` | `dock.grid` | The collision toggle left the dock |
| vpstate tab test | `tab_walks_the_bar_in_order_then_more` | `tab_walks_the_bar_in_order_g_vpstate` | More is gone |

Deleted tests (vpdock) and the reason each claim no longer exists:

- `every_registry_row_has_one_dock_home`, `the_catalogue_and_more_walk_the_section_lists`: the catalogue and More are gone. `each_id_has_one_primary_home` holds the one-home claim.
- `more_is_the_one_popover`, `more_lists_a_row_only_where_it_can_apply`: More is gone. The View ▸ Display (h) tests hold `listed_in`.
- `the_context_rail_lists_the_ready_context_rows`, `a_rail_toggle_and_a_more_toggle_give_one_state`, `the_context_rail_never_overlaps_the_dock`: the rail is gone.
- `the_dock_constructs_the_three_strip_commands_g_vpdock`: CancelCompute is now in the status bar (new harness test). ToggleShowAllToolpaths is in the toolpath eye. The view cube `ToggleProjection` source pin is lost; see §10.
- The old `the_dock_fits_a_320_pt_viewport`: rewritten as `the_dock_fits_a_320_pt_viewport_g_vpdock`.

New tests: `the_dock_of_each_workspace_holds_its_section_g_vpdock`, `the_guides_menu_lists_the_guide_rows_g_vpdock`, `cancel_all_jobs_lives_in_the_status_bar_g_vpdock`, `the_span_rows_are_one_line_of_chips_e6`, the popover-text claim in `every_popover_text_lies_inside_the_popover_e6`, and the Moves popover arm of the vpstate height-budget test.

## 8. Injections (each restored with `command cp -f`, `cmp` 0)

| Injection | Red test |
|---|---|
| Remove `set_max_height` | `every_popover_text_lies_inside_the_popover_e6` (Moves popover cuts `Entry`) |
| Span entries back in the key | `the_span_rows_are_one_line_of_chips_e6` (`Entry` painted 2 times) |
| Span chip click does nothing | `the_span_rows_are_one_line_of_chips_e6` |
| `shows_look` true in Simulation | `the_dock_of_each_workspace_holds_its_section_g_vpdock` |
| Tool deflection out of the sim block | that test + `each_id_has_one_primary_home` |
| Guides `.skip(1)` | `the_guides_menu_lists_the_guide_rows_g_vpdock` |
| `set_max_width` → `set_min_width(400)` | the 320 pt dock test, the vpstate height budget, `the_legend_never_covers_the_dock_or_the_gizmo_g_legend` |
| Cancel sends no event | `cancel_all_jobs_lives_in_the_status_bar_g_vpdock` |
| Outside click keeps `legend_open` | `an_outside_click_closes_the_popover_and_selects_nothing_g_vpstate` |
| Escape order swapped | `escape_closes_one_surface_at_a_time_g_vpstate` |
| `more_open` text in the dock | `the_retired_controls_have_no_second_home` |

## 9. Gates (after the last code edit)

- Group 1: e6 6 ok; e6 map row 4 ok; `command_surface_completeness` 17 ok; `component_contracts_up2` 27 ok; r5 4 ok; eye e6 6 ok; `mcp_wire_surface_pin` 2 ok (no snapshot change); `overlays_registry` 32 ok; up1 10 ok; vpstate 22 ok; s3 4 ok; vpdock 11 ok; `ui_string_hygiene` 2 ok. wp27 was red (anchor); the anchor edit fixed it.
- Group 2 + wp27: dc7 4 ok; dc6 8 ok; s1c 2 ok; up3 5 ok; `area_regions_overlay_by_area` 4 ok; wp27 13 ok.
- `--lib`: 747 passed, 0 failed, 2 ignored (66.10 s). One run; no hang.
- Clippy `-p rs_cam_viz --all-targets -- -D warnings`: exit 0 (run again after the wp27 edit).
- `rustfmt --edition 2024 --check`: clean on each changed Rust file.

## 10. Line counts

Crate diff: +1004 −2077. `viewport_overlay.rs` −527 net, `panel.rs` −354 net, `context_rail.rs` −125.

## 11. Open points and what is NOT done

- The view cube `ToggleProjection` source pin went with the deleted (c) test. The vpstate R5b test still checks the behaviour. The lead decides on a new pin.
- The vpstate tab test is a reduced rewrite and has no injection.
- The Guides menu closes after each click (the same as View ▸ Display).
- The design said Guides uses `draw_row`. The brief rule "a reason is a hover" won; `draw_row` is deleted.
- P7 texts: `registry.rs` docs name More, the catalogue and `super::context_rail` (lines 6, 43, 49, 72, 266, 282, 286, 1854, 1862, 2085, 2202). The refusal at line 2012 says "see All viewport options". `mcp_server.rs` `set_ui_view` description and the "dock.more" example. `non_default_count` stays.
- Not owned docs: `crates/rs_cam_viz/CLAUDE.md` names the catalogue; `src/state/CLAUDE.md` says "dock, catalogue".
- The F20/F23 catalogue sentence is not written. L9 waits. O1 and O2 wait (Reach default, `engage_pick_for_focus` unchanged).
- No GUI screenshot is taken. The whole viz suite and the core gate are not run (per the brief).

## 12. Files outside the owned list (mechanical, listed)

`src/ui/overlays/registry.rs`, `src/ui/setup_panel.rs`, `src/controller/tests/mod.rs`, `tests/viewport_draws_selected_only_wp27.rs`.
