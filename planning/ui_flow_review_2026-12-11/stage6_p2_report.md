# Stage 6 P2 report: the eyes on the object rows

Implementer report, 2026-12-15. Design: `STAGE6_DESIGN.md` §2.1, §2.2, §3 step 2, §4, §E2, §E5.
No commit.

## What I built

Each eye calls the one component `ui/components/eye.rs` (`eye`, `eye_dim`).
Each eye reads and writes through the registry or an existing `UiCommand`. The part adds no state.

| Row | Automation id | Reads | A click sends |
|---|---|---|---|
| Setup rail, Stock | `rail.setup.stock.eye` (new) | `registry::stock_display` | `ViewAction::ToggleOverlay("stock_box")` when Off or Box, `"stock_solid"` when Solid |
| Setup rail, Models (header) | `rail.setup.models.eye` (new) | registry row `model`, `get` and `precondition` | `ViewAction::ToggleOverlay("model")` |
| Setup rail, one model | `rail.setup.models.<i>.eye` (renamed, see Ids) | `model_visible` | `UiCommand::SetModelVisibility` (no change) |
| Toolpaths rail, header | `rail.toolpaths.show_all` (new) | registry row `all_toolpaths` | `UiCommand::ToggleShowAllToolpaths` |
| Toolpaths rail, one card | `rail.toolpaths.<i>.eye` (renamed, see Ids) | `rt.visible` and `toolpaths_to_draw` | `UiCommand::ToggleToolpathVisibility` |
| Simulation inspector, one toolpath | `inspector.simulation.toolpaths.<raw>.eye` (new) | `rt.visible` | `UiCommand::ToggleToolpathVisibility` (no change) |

- A refused registry row (for example, `model` with no 3D model, or `all_toolpaths` before a generate) draws a disabled eye. Its hover names the core reason.
- A toolpath card eye has three faces:
  - hidden: `eye(false)`;
  - visible and drawn now: `eye(true)`;
  - visible and not drawn now: `eye_dim`, with the hover "Draws when selected, or with Show all."
- The dim rule calls `toolpaths_to_draw(ToolpathDrawFilter::from_state(state), [(id, true, true)])`. The part adds no second predicate.
- The selected toolpath stays the default draw set. `state/viewport.rs` does not change.

## Visible changes (before → after)

- Toolpath card: before, the eye drew only with "Show all" on. After, the eye always draws. It is dim when the toolpath does not draw now.
- Card menu: before, "Hide" / "Show" was only in the menu with "Show all" on. After, the item is always in the menu, after "Generate".
- The "Generate All" button is now narrower by one eye square. The "Show all" eye is to its right.
- Setup rail: the Stock row and the Models row have an eye left of the chevron.
- Simulation inspector toolpath row: the eye is now the kit eye. Before, it drew only with "Show all" on. After, it always draws. It cannot paint dim (see open point 3).

## Ids (§E5)

- Added: `rail.setup.stock.eye`, `rail.setup.models.eye`, `rail.toolpaths.show_all`, `inspector.simulation.toolpaths.<raw>.eye`.
- Changed: the per-model eye and the card eye now record through the component, as `Button` with the face label ("Shown", "Hidden", "Shown, not drawn now"). The ids are `rail.setup.models.<i>.eye` and `rail.toolpaths.<i>.eye`.
- `inspector.simulation.toolpaths.<raw>.eye` is not in the §E5 list. The lead decides if it stays.

## Moved pins (old → new, why)

1. `tests/the_toolpath_card_is_five_elements_dc1.rs`, `the_card_still_draws_its_five_elements_dc1`:
   - old: `code.contains("if state.viewport.show_all_toolpaths")`, "UR5 keeps the eye only in all-toolpaths mode";
   - new: `!code.contains(..)`, "Stage 6 P2: the card eye always draws; no Show all guard";
   - why: the pin only held the deleted guard.
2. `tests/rail_row_menus_stage2.rs`, `the_toolpath_card_and_the_setup_header_have_one_menu_each`:
   - old: the card menu list without "hide";
   - new: `"hide"` after `"generate"`;
   - why: the menu item lost its guard.
3. `viewport_draws_selected_only_wp27`: no claim held the guard. It did not change and it stays green.

## The new sentry

`crates/rs_cam_viz/tests/every_object_has_one_eye_e6.rs`, 3 tests:

- `the_setup_rail_rows_carry_an_eye_e6`: renders the Setup rail. Both eyes record as `Button`. A click on the stock eye flips the stock display between Off and drawn through the controller.
- `every_toolpath_card_has_an_eye_with_show_all_off_e6`: with "Show all" off, it checks that both card eyes and `rail.toolpaths.show_all` record. With no selection, both card eyes are dim. With the first card selected, that eye is "Shown". A click hides the second card through the controller; the face is then "Hidden".
- `only_the_token_module_holds_an_eye_glyph_e6`: scans `src/ui/` with `//` comments removed. Only `ui/tokens.rs` holds an eye glyph. The anchor needs exactly 2 hits in `tokens.rs`. `NOT_YET_ON_THE_KIT` lists `ui/sim_op_list.rs`; the test fails when that file holds no glyph, so the list cannot go stale.

## Injections

1. The `if state.viewport.show_all_toolpaths {` guard put back around `draw_eye` in `toolpath_panel.rs`. Result: RED, `every_toolpath_card_has_an_eye_with_show_all_off_e6`, "the rail records no eye `rail.toolpaths.0.eye`". I restored the file with `command cp -f` and `cmp` showed it identical to my version.
2. A literal `"\u{1F441}"` added to `toolpath_row_controls.rs`. Result: RED, `only_the_token_module_holds_an_eye_glyph_e6`, `["ui/toolpath_row_controls.rs"]`. I restored the file with `command cp -f` and `cmp` showed it identical to my version.

## Gates

Each gate ran through `scripts/cargo_lane.sh` with `-j 4` and in `timeout`.

- The first run covered 30 test files: the 9 named gates, the 20 files that the `rg` scan found (`overlays_registry` included) and `the_sim_row_offers_its_visibility_control_ur3`. 29 were green. `the_setup_rail_is_one_weight_dc4` was red: `every_resource_row_is_one_dense_line_dc4` counts `resource_row(ui,` on one line, and rustfmt had split the Models call. The fix puts the call on one line (`let any = ..`). The test does not change.
- Selected lines from the first run:
  - `every_object_has_one_eye_e6`: `test result: ok. 3 passed`
  - `viewport_draws_selected_only_wp27`: `test result: ok. 13 passed`
  - `the_inspector_draws_only_kit_rows_w6`: `test result: ok. 3 passed`
  - `ui_string_hygiene`: `test result: ok. 2 passed`
  - `the_toolpath_card_is_five_elements_dc1`: `test result: ok. 6 passed`
  - `component_contracts_up2`: `test result: ok. 27 passed`
  - `the_inspector_text_is_bounded_ic1`: `test result: ok. 7 passed`
  - `pin_section_fixes_in_place_r2`: `test result: ok. 4 passed`
  - `setup_deletion_routes_wp28`: `test result: ok. 3 passed`
  - Each of the other files also printed `test result: ok`; the logs are in the scratchpad.
- `cargo test -p rs_cam_viz -q --lib` (`timeout 300`, run 1): `test result: ok. 746 passed; 0 failed; 2 ignored`. The known flake did not hang, so no second run was necessary.
- Clippy run 1: red, two `clippy::needless_pass_by_value` errors (`resource_row` `row_eye`, `draw_generate_all` `show_all`). The fix passes both values by reference.
- Clippy run 2 (`-p rs_cam_viz --all-targets -- -D warnings`): rc 0. It also compiles the lib test target.
- After both fixes:
  - `every_object_has_one_eye_e6`: `test result: ok. 3 passed`
  - `the_setup_rail_is_one_weight_dc4`: `test result: ok. 6 passed`
  - `rail_row_menus_stage2`: `test result: ok. 7 passed`
  - `viewport_draws_selected_only_wp27`: `test result: ok. 13 passed`
- `rustfmt --edition 2024 --check` on the six changed files: clean.
- The `--lib` run came before the by-reference fix. That fix changes only argument types, and clippy compiled the result.

## Breaks

- `toolpath_panel::draw_eye` and `toolpath_row_controls` lose the Show all guard.
- The card menu always holds "Hide" / "Show".
- `resource_row` returns `ResourceRowOut { row, eye_clicked }`, not a `Response`. It is private, so no caller outside `setup_panel.rs` changes.

## Open points (the lead decides)

1. BLOCKED, stop rule §5: the Obstacles and Pins section header eyes (ruling L1). I did not edit `obstacles.rs`, `pins/mod.rs` or `section.rs`. Each needs a file that another part owns or that no part owns:
   - `SectionHeader` lives in `ui/components/card.rs`, not in `section.rs`. A trailing eye slot needs a `trailing_ui` hook in `card.rs`.
   - `obstacles::draw_list` gets no `AppState`. The eye needs a `shown: bool` field in `ObstacleListInputs`, which `properties/mod.rs` (P3) builds at line 1765. `draw_list` then pushes `ViewAction::ToggleOverlay("obstacles")`.
   - `pins::draw(ui, &PinSummary) -> bool` gets no state and no events. The Pins section has no `SectionHeader`; it draws `ui.label(text::body_strong("Alignment pins"))`. The eye needs a new signature, which changes `properties/stock.rs:227` (no part) and `properties/mod.rs:1492` (P3). It then pushes `ToggleOverlay("alignment_pins")`.
2. The fourth eye copy is in `ui/sim_op_list.rs:432-450`. It has raw "👁" / "⊘" and the Show all guard, and `the_sim_row_offers_its_visibility_control_ur3` pins it. P2 does not own the file. The sentry lists it in `NOT_YET_ON_THE_KIT`.
3. `toolpath_row_controls` cannot paint the dim eye. It gets no selection, and its caller `model_sim_panels.rs:590` is not owned.
4. Alias: `setup_panel::MODEL_EYE_SHOWN` and `MODEL_EYE_HIDDEN` stay, now as `= tokens::EYE_SHOWN` / `tokens::EYE_HIDDEN`. The only reader is `ui/overlays/context_rail.rs:24,43-45` (P6 deletes it). To remove the alias now, change those lines to read `tokens::EYE_*` and delete the two constants.
5. Stock eye: no event writes `set_stock_display` directly. The eye toggles the overlay row that draws now. If Box and Solid are both on (possible only through MCP), the first click turns off Solid only and Box stays shown.
6. `component_contracts_up2` was green in this run (27 passed). P1 saw a red `the_raw_drag_value_allowance_is_not_vacuous_ui10`.
