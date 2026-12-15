# Stage 3 P4 report: the add-operation picker

Date: 2026-12-15. Author: rs-cam-implementer. Design: `STAGE3_DESIGN.md` §2.4, §3 step 4, §4, §E3.
Status: not committed. The lead reviews the diff and commits.

## Files

- `crates/rs_cam_viz/src/ui/toolpath_panel.rs` (changed; the partial work finished)
- `crates/rs_cam_viz/tests/an_empty_queue_offers_add_toolpath_g_emptyadd.rs` (changed)
- `crates/rs_cam_viz/tests/the_picker_has_five_groups_and_fits_700_s3.rs` (new)
- `ui/toolpath_row_controls.rs`: no change. `card_menu` is in `toolpath_panel.rs`, not in this file.
- `ui/actions.rs`: no change. P2 already calls `toolpath_panel::add_menu_items` for `ActionId::AddToolpath` (`actions.rs` `menu_items`). No stand-in was left.

## What I built

1. ONE list for the three doors. `add_menu_items` is `pub(crate)`. The rail "+ Add toolpath", the empty state "Add toolpath" and the Toolpath menu "Add toolpath ▸" call it. No second list.
2. Groups: one header per `OpGroup::ALL`, the Geodesic template first in Roughing, a `ScrollArea` (`id_salt("add_toolpath_picker")`, max height = content height - 2 * `SPACE_7`). Kept from the partial work.
3. A greyed item: the hover is the reason only. One owner: `pub fn menu_requires(GeometryRequirement) -> &'static str`, with three `pub const` texts. The Geodesic template reads the same function (the `Adaptive3d` need).
4. An active item: the hover is `spec.description` (P1 pins 60 chars or fewer).
5. Zero tooltip delay inside the picker only: `with_instant_tooltips` sets `interaction.tooltip_delay = 0.0` for the draw of the list and puts the old value back after.
6. `card_menu` reads the action table: Generate is `actions::row_item(ActionId::Generate, state, Target::Toolpath(id))`; Duplicate and Delete take their event from `actions::event(ActionId::Duplicate | Delete, ..)` and Delete takes the label `row_menu::DELETE`. `card_menu` now takes `&AppState` (it took `&ViewportState`).

## Where the code differs from the design

- §2.4 says `ui.style_mut().interaction.tooltip_delay` [I]. In egui 0.36.2 the field name is correct, but egui reads it from the GLOBAL style: `containers/tooltip.rs:235-238` `response.ctx.global_style()`. A `ui.style_mut()` change has no effect. The code uses `ctx.global_style_mut` for the draw of the list only, and restores the old value. A tooltip decides inside the `on_hover_text` call, so no other surface sees the zero.
- §3 step 4 says `row_item` for Duplicate and Delete. The kit `RowMenu` has fixed slots `.duplicate(Option<AppEvent>)` and `.delete(&'static str, AppEvent)` that take an event, not an `Item` (`components/row_menu.rs:220-231`, P2's file). So Duplicate and Delete read `actions::event`; Generate reads `actions::row_item`. The kit order and the words do not change.
- §4 says "every `Cuts2d` item is off". Face is stock based (`is_stock_based`), so it stays on with one STL. The test asserts "on exactly when `add_menu_offers`" and hovers each greyed item (Pocket, Profile, Adaptive 2D, Zigzag, Chamfer).

## Visible changes (before -> after)

| Where | Before | After |
|---|---|---|
| Greyed 2D item hover | description + "Requires a drawing (SVG/DXF) or a STEP model with faces" | "Needs a drawing (SVG or DXF) or STEP faces" |
| Greyed 3D item hover | description + "Requires 3D mesh (STL/STEP)" | "Needs a mesh (STL or STEP)" |
| Greyed drawing-and-mesh item hover | description + "Requires both 2D curves and 3D mesh" | "Needs a drawing and a mesh on one model" |
| Greyed Geodesic template hover | template text + "Requires 3D mesh (STL/STEP)" | "Needs a mesh (STL or STEP)" |
| Hover delay in the picker | 0.5 s (egui default) | 0 s |
| Rail button, groups, scroll | (partial work, uncommitted) | kept as in §E3 |

## Automation ids

No id changes and no new id. `rail.toolpaths.add` stays. The picker items record as `WidgetKind::MenuItem` with the slug of the op label under the scope of the door (partial work, kept).

## Moved pins and texts

- `an_empty_queue_offers_add_toolpath_g_emptyadd`: the open-menu check was "Roughing" and "Engraving and inlay" (partial work). Now: `OpGroup::ALL[0].label()` only. Why: the list scrolls, so the last header sits below the visible part and egui does not paint it.
- `MENU_2D_REQUIRES` text: "Requires a drawing (SVG/DXF) or a STEP model with faces" -> "Needs a drawing (SVG or DXF) or STEP faces" (§E3).

## The new test (`the_picker_has_five_groups_and_fits_700_s3`, 3 tests)

A 1400 x 700 frame, one STL, one Face row; a click on "+ Add toolpath".
1. `the_picker_stays_on_a_700_screen_and_scrolls_s3`: each foreground area (`Memory::area_rect`) is inside 0..700.
2. `the_picker_draws_the_five_groups_in_order_s3`: wheel down over the list; the first-seen order of the headers equals `OpGroup::ALL`.
3. `a_greyed_item_names_its_reason_and_an_active_item_its_description_s3`: each greyed 2D item scrolls into view; a hover from rest paints `menu_requires(..)` and not the description; the active "Adaptive 3D" paints its description. The hover reads 10 still frames (0.17 s at `predicted_dt`), below the egui default delay 0.5 s, after 0.5 s at rest away from the list (more than `tooltip_grace_time` 0.2 s). The constants are cited from `egui-0.36.2/src/style.rs:1486-1488` and `input_state/mod.rs:1079` in the test doc.

## Injections (each restored with `command cp -f` from a copy outside the repo; `cmp` equal)

| Injection | Result |
|---|---|
| 3: replace the `ScrollArea` with `ui.scope` | RED: popup `[[8.0 0.0] - [172.7 900.0]]` leaves the 700 screen; the group order test also red |
| Remove the `tooltip_delay = 0.0` line | RED: greyed `Pocket` shows no reason in 10 frames |
| Greyed hover = description + reason | RED: greyed `Pocket` hover is not the reason only |

## Gates

Sentries (one run, `-j 2 -- --test-threads 2`), all `ok`:

- the_picker_has_five_groups_and_fits_700_s3, an_empty_queue_offers_add_toolpath_g_emptyadd, the_add_menu_offers_what_one_model_serves_m10, every_add_door_takes_one_model_and_tool_q7, one_draft_for_every_add_door_s11, add_toolpath_via_gui_g_guiadd, rail_row_menus_stage2, the_inspector_draws_only_kit_rows_w6, the_menus_read_one_action_table_s3, plus the_toolpath_card_is_five_elements_dc1 and ui_string_hygiene (they scan `toolpath_panel.rs` strings and `card_menu(`).
- 11 binaries, 11 lines `test result: ok.` (9, 2, 2, 2, 7, 2, 3, 4, 3, 6, 2 passed; 0 failed).

`cargo test -p rs_cam_viz -q --lib` (`--test-threads 2`):
- Run 1: 746 of 747 pass. `compute::worker::tests::with_no_settings_the_budget_is_half_of_the_system_memory` ran over 60 s and the 600 s `timeout` stopped the run (rc 124).
- The same test alone: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 746 filtered out; finished in 0.00s`.
- Run 2 with `--skip` of that test: `test result: ok. 744 passed; 0 failed; 2 ignored; 0 measured; 1 filtered out; finished in 57.45s`.
- The test is in `compute/worker.rs` (the memory budget), not in a file of this part. The lead decides if it is a parallel-run hang to look at (open point 4).

Clippy (root CLAUDE.md full line, `-D warnings`): rc 0, no lint. Only the known future-incompat notice for `nom v3.2.1`, `quick-xml v0.22.0`.

rustfmt `--check` (edition 2024) on the three files: clean.

## Breaks

- `toolpath_panel::menu_requires`, `MENU_MESH_REQUIRES`, `MENU_ITEMS_AND_MESH_REQUIRES` are new public items. `MENU_2D_REQUIRES` keeps its name; its text changes.
- `card_menu` signature: `&ViewportState` -> `&AppState` (private function).

## Open points

1. The hover of the ACTIVE Geodesic template (`MENU_GEODESIC_PAIR_HOVER`) is about 150 characters, over the 60-character rule for op descriptions. It is not a `spec.description`, so P1's pin does not see it. The lead decides if it gets a short text.
2. The zero delay is a global style change for the time of the draw. If a future egui reads the delay at the end of the frame, the picker shows the default delay again; test 3 then goes red.
3. The advisor was not called: no advisor tool is in this session.
4. `with_no_settings_the_budget_is_half_of_the_system_memory` hung once in a parallel `--lib` run and passes alone. It does not touch the picker.
