# Stage 6 P7a report (implementer)

Date: 2026-12-16. No commit. The lead reviews the diff by path.

## 1. L10: the Simulation dock is two lines

- `viewport_overlay::dock_bar` draws the dock in ONE `horizontal_wrapped`.
  Line 1: Look (when shown), Stock Off · Box · Solid, Grid, Guides.
  In Simulation, `ui.end_row()` starts line 2: `simulation_block`.
- Line 2: "Simulated stock" (check) and its opacity slider beside it,
  "Colour" Solid · Deviation · By height, "Tool deflection", "Generator
  steps", and "Active step" beside the parent only while the parent is on.
- `panel::draw_stock_opacity`: a compact slider,
  `STOCK_OPACITY_SLIDER_WIDTH = 2.0 * tokens::SPACE_7` (64 pt), no value
  text, no caption. The value and the 0.15 note are on hover.
- New `panel::colour_segments`: an inline caption and one selectable
  button per offered word. `colour_choice` (the legend) and
  `colour_segments` share `colour_offer`. `ChoiceRow` is not used here,
  because its 116 pt label column does not fit a dock line.
- Ids kept: `dock.simulated_stock`, `dock.stock_opacity`,
  `dock.stock_colour`, `dock.stock_colour.<solid|deviation|by_height>`,
  `dock.tool_deflection`, `dock.generator_steps`,
  `dock.active_step_highlight`. No id changed.
- Claim `the_simulation_dock_is_two_lines_g_vpstate`: at 1400 × 700 and at
  857 × 548 (the viewport rect of capture `s6_p6_simulation.png`), with
  results, the `dock.*` widgets fall in exactly 2 lines (same centre y
  within `ROW_ACTION / 2`). The test names the members of each line. The
  dock height is at most `ROW_DENSE + 2 ROW_ACTION + 4 SPACE_2 + 2` = 92 pt.
  The measured height passes this bound.

## 2. The Guides menu stays open

- New door `automation::check_menu_button`: `MenuButton` with
  `MenuConfig::close_behavior(PopupCloseBehavior::CloseOnClickOutside)`,
  the same record as `menu_button`. A click outside or Escape closes it.
- `viewport_overlay::guides_menu` calls the new door.
- Claim `the_guides_menu_stays_open_for_a_second_click_g_vpdock`: open
  `dock.guides`, click two ready rows. Each row flips, and the menu stays
  open after each click. A click outside closes it.
- `automation.rs` is not in the owned list. It is the menu door that the
  brief permits ("in the menu door").

## 3. L9: a one-row group is a direct item of View ▸ Display

- `actions::display_menus` counts the listed rows of each group: 0 draws
  nothing, 1 draws the row as a direct item, 2 or more draw a submenu.
- Id scheme: a direct item is `menu.view.display.<slug(row.label)>`, for
  example `menu.view.display.view_cube`. A submenu item keeps
  `menu.view.display.<group>.<slug(row.label)>`.
- Ids removed: `menu.view.display.<group>` and its item for each group
  with one row in a workspace (for example `menu.view.display.view`,
  `menu.view.display.view.view_cube`).
- `view_display_lists_every_row_of_the_workspace_g_vpdock` is rewritten:
  the top level of Display is exactly the multi-row group slugs plus the
  direct item slugs; a direct item is a `MenuItem` with the row label;
  a non-vacuity count needs at least one direct item per workspace.
  New helper `open_display`; `open_display_group` uses it.

## 4. §2.8 words (old → new)

| Place | Old | New |
|---|---|---|
| registry.rs module doc | the All viewport options catalogue (`super::panel`) | the legend (`super::legend_rail`) and View ▸ Display (`crate::ui::actions`) |
| registry.rs `DockGroup` doc | The place of a row in `More` and in the catalogue … draw order of `More` and the catalogue | The place of a row in View ▸ Display … the order of View ▸ Display |
| registry.rs `DockGroup::Scene` doc | A single row of the Scene section | A row of the scene that is no one object |
| registry.rs `DockGroup::ALL` doc | the order `More` and the catalogue draw them | the order View ▸ Display draws them |
| registry.rs `CURVES_OFF` (reason) | switch Scene ▸ Curves and edges on | switch on Curves and edges (Guides) |
| registry.rs `group` field doc | in `More` and the catalogue | in View ▸ Display |
| registry.rs `context` field doc | the context rail … offers as a chip (`super::context_rail`) | can draw only while its precondition holds. No surface reads the flag since Stage 6 P6. |
| registry.rs `scope` doc | `More` does not list it; the catalogue lists every row | no surface lists it |
| registry.rs `RowScope` doc | (R5c, the More menu review) | (R5c) |
| registry.rs `listed_in` doc | True when `More` lists the row | True when a surface (the dock, the legend, View ▸ Display) lists the row |
| registry.rs rest_heatmap hover | clears Scene ▸ Model ▸ Reach | clears the Reach colour |
| registry.rs reach_map reason | switch Scene ▸ Model on | switch the model eye on |
| registry.rs reach_map hover | Clears Scene ▸ Model ▸ Rest | Clears the Rest colour |
| registry.rs `rows` doc | The dock, the catalogue and the dock sentry | The dock, View ▸ Display and the dock sentry |
| registry.rs listing doc | The catalogue lists every row in addition | View ▸ Display lists every row in addition |
| registry.rs `toggle_overlay` doc | the context rail … `More` and the context rail write | The legend chips and the inspector map rows write |
| registry.rs unknown id refusal | see All viewport options | see View ▸ Display |
| registry.rs effective default doc | and the catalogue's Changed filter | (removed) |
| registry.rs `non_default_count` doc | The dock's catalogue button carries the count … | (removed; the first sentence stays) |
| toolpath_row_controls.rs:71, toolpath_panel.rs:1150 | Cutting moves are hidden globally (Overlays ▸ Toolpath ▸ Cutting moves). Enable … there | Cutting moves is off (legend ▸ Moves). Switch it on there … |
| toolpath_row_controls.rs:97, toolpath_panel.rs:1168 | Rapid moves are hidden globally (Overlays ▸ Toolpath ▸ Rapids). Enable … there | Rapids is off (legend ▸ Moves). Switch it on there … |
| preferences.rs:907 (not owned, one line) | The dock Scene section changes it at once. | The dock Look control changes it at once. |

Kept: the tier_map hover "Toolpath ▸ Plan multi-tool finishing…". That
menu item still exists (`actions.rs`). The material and tool "catalogue"
texts have another meaning and stay.

## 5. MCP texts

- `rs_cam_mcp/src/server.rs` `overlays` doc: "the rows of the GUI's
  viewport catalogue (All viewport options) — the same list the panel
  renders" → "the rows of the GUI's overlay registry — the same list that
  View ▸ Display shows"; "the reason string the panel prints beside the
  greyed row" → "the GUI shows on the greyed control".
- `server.rs` `display_mode` doc: "the three-way control of the dock Scene
  section … the reason the dock prints" → "the three-way Look control of
  the dock … the reason the dock gives on hover".
- `mcp_server.rs` `get_ui_widgets`: example `dock.more` → `dock.guides`.
- `mcp_server.rs` `set_ui_view`: "the ids of the GUI's All viewport options
  catalogue" → "the ids of the GUI's overlay registry, the rows of View ▸
  Display"; "the three-way control of the dock Scene section" → "the
  three-way Look control of the dock".
- Snapshot `tests/snapshots/mcp_wire_surface.json`: 2 lines out, 2 lines
  in. Both are `description` strings (the `overlays` and `display_mode`
  fields). I read each line: only the text changes. The tool
  descriptions of `mcp_server.rs` are not in the snapshot.

## 6. Docs

- `crates/rs_cam_viz/CLAUDE.md`: the `ui/overlays/` row → "The overlay
  registry, the row renderer of the dock and the legend" (3751 chars).
- `src/state/CLAUDE.md`: "`overlays.rs`: dock, catalogue,
  `ModelVisibility`" → "dock and legend state, `ModelVisibility`"
  (3637 chars).

## Injections (one run, all three at once, each restored with `cp`)

Injected: committed `viewport_overlay.rs` (the simulation block outside
the wrapped layout, Guides on `menu_button`) and committed `actions.rs`
(a submenu for every group).

- RED `the_simulation_dock_is_two_lines_g_vpstate`: "1400 × 700: the
  Simulation dock is two control lines", left 6.
- RED `the_guides_menu_stays_open_for_a_second_click_g_vpdock`: "the
  Guides menu stays open after a click on `origin_axes`", left
  `Some(false)`.
- RED `view_display_lists_every_row_of_the_workspace_g_vpdock`: "Setup:
  `menu.view.display.view_cube` is not recorded".
- Restore: `cmp` equal; the two sentries are green again (see gates).

## Gates

- vpstate: `test result: ok. 23 passed`; vpdock: `test result: ok. 12 passed`.
- Batch 1 (15 binaries: the brief list and the first five `rg -l` hits):
  15 × `test result: ok`, no failure.
- Batch 2 (the other 20 `rg -l` hits): 20 × `test result: ok`, no failure.
- `mcp_wire_surface_pin` without the update switch: `test result: ok. 2 passed`.
- After `rustfmt`: vpstate 23, vpdock 12, overlays_registry 32,
  ui_string_hygiene 2, wire pin 2: all `ok`.
- `cargo test -p rs_cam_mcp -q`: `test result: ok. 42 passed` (and an
  empty doc-test binary).
- `cargo test -p rs_cam_viz -q --lib`: `test result: ok. 747 passed; 0
  failed; 2 ignored`. The budget flake did not hang (one run).
- `cargo clippy -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`:
  exit 0, no warning from the workspace.
- `rustfmt --edition 2024 --check`: my files are clean after `rustfmt` on
  `panel.rs`, `automation.rs` and the vpdock test. `rs_cam_mcp/src/server.rs`
  shows two diffs (lines 15, 5582) that the committed file also shows;
  they are not mine. No other file changed.

## Not done and open points

- The `context` field of `OverlayRow` has no reader since P6. I did not
  delete it (out of scope). The lead decides.
- O1, O2, F20 camera framing (P7b): not touched.
- No screenshot of the new dock (no GUI run in this stage).
