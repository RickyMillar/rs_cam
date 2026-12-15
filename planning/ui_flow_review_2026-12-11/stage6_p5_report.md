# Stage 6 P5 report: View ▸ Display from the overlay registry

Date: 2026-12-16. Design: `STAGE6_DESIGN.md` §2.6, §3 step 5, §4. Not committed.

## What I built

1. `ActionId::OverlayRows`: one table row "Display" in the View menu, after "Next stock colour" (`M::View`, no key, `S::Viewport`).
2. `menu_items` expands the row. `display_menus` draws one submenu per `DockGroup` (in `DockGroup::ALL` order) that holds a row `listed_in` the workspace. `display_items` draws one `ActionId::Overlay(row.id)` item per listed row, in `ROWS` order. The label is `row.label`.
3. Group captions: `display_caption(group)` = `DockGroup::caption`, else "View" (View), "Paths" (Paths), "Scene" (Scene).
4. `checked(Overlay(id))` = flag on AND `RowState::of(..).draws()`. `checked` is now `pub` (the sentry reads it).
5. `enabled(Overlay(id))` = Ok when `RowState` is ready or draws; else `Err(RowState::reason())`. The menu item shows the reason as the disabled hover. The S, P, R, X keys read the same predicate.
6. The keyed rows S, P, R, X move to `MenuId::None`. The generated item takes the key text from them (`row(ActionId::Overlay(id))`).
7. Readiness: the "Display" row is a disabled item with the reason "The Readiness workspace draws no viewport."
8. Lead item: `ViewAction::SetStockDisplay(StockDisplay)`. The handler calls `registry::set_stock_display`; a refusal changes nothing. The Setup rail stock eye sends `Off` when the stock shows, else `Box`.

## The menu as built

| Workspace | Items | Groups (items) |
|---|---|---|
| Setup | 16 | View 1, Model 1, Stock 2, Tool 1, Obstacles 1, Pins 3, Scene 7 |
| Toolpaths | 34 | View 1, Model 5, Stock 2, Tool 1, Obstacles 1, Pins 3, Scene 8, Paths 13 |
| Simulation | 35 | View 1, Stock 6, Tool 2, Obstacles 1, Pins 3, Scene 7, Paths 15 |

Every one of the 41 rows has an item in at least one workspace (the sentry holds it).

## Deleted (break)

- `ActionId::ViewportOptions`, its table row "Viewport options" and the key O.
- `ViewAction::ToggleViewportOptions`. No other file sent it. The dock "More" popup writes `state.overlays.open` itself, so the All viewport options window still opens from the dock. I did not touch the window.
- The H key refusal "Switch on Show all toolpaths first. Else only the selected toolpath draws." H now needs only a toolpath.

## Visible changes (before → after)

- View menu: four overlay items (Stock box, Cutting moves, Rapids, Collisions) and "Viewport options (O)" → one "Display ▸" submenu with all listed rows by group.
- An overlay item that cannot draw: was checked by its flag and enabled for "off" → now unchecked and greyed, with the reason on hover.
- Key O: opened the options window → does nothing.
- H: refused with Show all off → hides or shows the selected toolpath.
- Shortcut window: S, P, R, X move from the "View" section to "Other keys" (their rows are `MenuId::None`).
- Stock eye with Box and Solid both on: one click hid Solid only → one click hides the stock.

## Ids

`menu.view.display`, `menu.view.display.<slug(caption)>` (`view`, `model`, `stock`, `tool`, `obstacles`, `pins`, `scene`, `paths`), `menu.view.display.<group>.<slug(row.label)>`, for example `menu.view.display.model.model_colour_reach`. Deleted: `menu.view.viewport_options` and the four direct items `menu.view.<label>`.

## Moved pins (old, new, why)

1. `the_viewport_dock_reaches_every_option_g_vpdock`, `o_opens_the_catalogue_and_shift_o_is_retired_g_vpdock` → `no_row_binds_a_bare_o_and_the_options_row_is_gone_g_vpdock`. Old: one bare O row, `A::ViewportOptions`, the toggle arms. New: no `ViewportOptions`, `ToggleViewportOptions` or `key(NONE, Key::O)` in the table; Ctrl+O is the only O; exact modifier match; no `pinned`. Why: §2.6 deletes the row and the key.
2. Same file, new arms (h), (i): `view_display_lists_every_row_of_the_workspace_g_vpdock`, `a_row_that_cannot_draw_is_unchecked_and_greyed_g_vpdock`, `the_overlay_keys_stay_and_readiness_greys_display_g_vpdock`, `the_action_table_holds_no_second_overlay_list_g_vpdock`, `each_id_has_one_primary_home_g_vpdock`. The menu test opens the real menu bar (View, Display, group) by clicks and reads the record.
3. Kept: arms (a), (b), (c), (e), (f), (g) (More, catalogue, context rail). They still hold; P6 deletes them with their surfaces.
4. `every_object_has_one_eye_e6`: new `one_click_on_the_stock_eye_hides_box_and_solid_e6`.

## Injections (each red, then restored with `command cp -f`, `cmp` identical)

1. §4 injection 2: `checked(Overlay)` returns `(row.get)(state)` → RED `a_row_that_cannot_draw_is_unchecked_and_greyed_g_vpdock` ("a row that cannot draw is unchecked", left `Some(true)`).
2. §4 injection 7: `display_items` skips `orientation_gizmo` → RED `view_display_lists_every_row_of_the_workspace_g_vpdock` ("Setup: `menu.view.display.view` records the rows of the group", left `[]`).
3. Lead item: the committed `setup_panel.rs` (eye sends `ToggleOverlay`) → RED `one_click_on_the_stock_eye_hides_box_and_solid_e6` (sent `[View(ToggleOverlay("stock_solid"))]`).

## Gates (`test result:` lines)

- the_viewport_dock_reaches_every_option_g_vpdock: ok. 16 passed (re-run after the last edit: ok. 16 passed)
- the_menus_read_one_action_table_s3: ok. 4 passed
- the_shortcut_window_scrolls_and_lists_each_key_once_s3: ok. 4 passed
- escape_never_changes_the_workspace_r5: ok. 4 passed
- viewport_draws_selected_only_wp27: ok. 13 passed
- cut_metric_cards_read_the_gate_g_cutcards: ok. 22 passed
- every_object_has_one_eye_e6: ok. 6 passed
- the_dock_states_read_live_state_g_vpstate: ok. 22 passed
- overlays_registry: ok. 32 passed
- ui_string_hygiene: ok. 2 passed
- the_simulation_page_is_summary_first_dc6: ok. 8 passed
- file_dialogs_run_off_the_frame_f218: ok. 3 passed
- Tests that name `actions` or `setup_panel` (`rg -l`): every_side_panel_fits_its_width_g_panelfit ok. 4 passed, 2 ignored; new_and_save_as_keep_the_guard_s3 ok. 8 passed; rail_row_menus_stage2 ok. 7 passed; setup_deletion_routes_wp28 ok. 3 passed; the_setup_rail_is_one_weight_dc4 ok. 6 passed; the_toolpath_card_is_five_elements_dc1 ok. 6 passed
- `--lib`: ok. 747 passed; 0 failed; 2 ignored (one run, no hang)
- clippy `-p rs_cam_viz --all-targets -D warnings`: clean (one `type_complexity` fix in the test, then clean)
- rustfmt `--edition 2024 --check`: the four files pass

## Where the code differs from the design

1. `checked` = flag AND `draws()`, not `draws()` alone. `RowState::Stale` does not read the flag, so `draws()` alone can check a row whose flag is off.
2. The "Display" row in Readiness is a disabled item, not a submenu.
3. §4 asks for a source anchor for each home. The SimDock (7 ids) and Guides (9 ids) homes do not exist until P6, and `orientation_gizmo` has only the menu. The table gives them `None`; 24 ids have an anchor now. P6 adds the anchors.
4. The second-list scan skips a registry label that is the label of another command of the table ("All toolpaths" is File ▸ Direct export ▸ All toolpaths).

## Open points

1. The enabled rule changes the keys: S, P, R, X can no longer switch OFF a row that has its flag on but cannot draw (for example P in Setup). `apply_view_action` still lets an off through. This follows §2.6; the lead confirms.
2. S, P, R, X now list under "Other keys" in the shortcut window. If the lead wants them under "View", the rows need a menu id that `menu_items` skips.
3. The design capture "P5 View ▸ Display open in Toolpaths and Simulation" is for the lead.
4. No advisor tool was available, so I made no advisor call.
