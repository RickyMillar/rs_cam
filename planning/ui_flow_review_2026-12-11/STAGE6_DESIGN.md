# Stage 6 design: a viewport control lives with the thing it changes

Date: 2026-12-15. Closes M15, F30, F23, F19, F20 (`FIX_PLAN.md` Stage 6). Operator direction of 2026-12-15 (the brief). Tags: [C] read in the code, [M] measured in a campaign file, [I] inferred.

## 1. Recommendation

1. The registry (`ui/overlays/registry.rs`) stays the ONE owner of the 41 ids, flags, preconditions and reasons. Each id gets ONE primary home (§2.1) and ONE generated View menu row.
2. New homes come first: object eyes (P2), "Show on model" rows in the inspector (P3), legend chips that switch and show their scale (P4, closes F19), the View menu generated from the registry (P5).
3. Then P6 deletes More, the All viewport options window, its filter and footer, the context rail, and the "eye, C and R" hint. The dock keeps Look, Stock, Grid, Guides and the Simulation layers, each with a label. "Cancel all jobs" moves to the status bar.
4. P7 frames the stock and the model in the FREE viewport area on load, import, Reset View and the first result (F20), and stops two automatic starts (F23: the Reach default, the pick mode on select).
5. Seven parts. Files are disjoint except three files that two parts edit in sequence (§3). Each part ends with its named sentries, `rs_cam_viz --lib` and clippy.

## 2. The decided design

### 2.1 One home for each id

The home kinds: **Eye** (an object row), **Legend** (a chip popover), **Inspector** (a "Show on model" `PropRow`), **SimDock** (the Simulation dock block), **Dock** (the global bar), **Guides** (the dock "Guides ▾" menu), **Menu** (View menu only). Every id also has its View menu row (§2.6). The full table with today's place is §E2.

| Home | Ids |
|---|---|
| Eye | `model` (Models rail row), `stock_box` + `stock_solid` (Stock rail row eye: Off ↔ Box, through `registry::set_stock_display`), `obstacles`, `alignment_pins`, `all_toolpaths` (toolpath rail "Show all"), per-toolpath `visible` (not a registry row) |
| Legend | `cutting_moves`, `rapids`, `entry_markers`, `tool_profile_ghost`, `span_entry`, `span_lead_out`, `span_link_bridge`, `span_dressup`, `move_colour_palette`, `move_colour_engagement`, `move_colour_advance_per_tooth` (all on the "Moves" chip), `collisions` (the "Collisions" chip) |
| Inspector | `reach_map` (Geometry tab), `rest_heatmap` (Passes tab), `area_regions` (the "Region order" row of a 3D Adaptive), `tier_map` (the planner window preview), `pin_ghost` (the Alignment pins section) |
| SimDock | `simulated_stock` (with the opacity slider), `stock_colour_solid`, `stock_colour_deviation`, `stock_colour_by_height`, `tool_deflection`, `generator_steps`, `active_step_highlight` |
| Dock | `grid`, the Stock control (`stock_box`, `stock_solid` second door, same setter), the Look control (`set_display_mode`, not a row) |
| Guides | `origin_axes`, `datum`, `flip_axis`, `curves`, `selection_outline`, `selection_states`, `open_path_ends`, `boundary_outline`, `height_planes` |
| Menu | `orientation_gizmo` (the view cube itself is the camera control) |

Rule: a control draws only where its row is `listed_in(workspace)` [C registry.rs:352]. So a Simulation layer never shows greyed in Toolpaths, and a map row never shows for an op kind that cannot make it.

### 2.2 Eyes (P1 kit, P2 rows)

- New component `ui/components/eye.rs`: `pub fn eye(ui, id: &str, shown: bool, hover: &str) -> egui::Response`. It paints `tokens::EYE_SHOWN` or `tokens::EYE_HIDDEN` (new tokens; the values move from `setup_panel.rs:194/196` `MODEL_EYE_SHOWN` / `MODEL_EYE_HIDDEN`), records `WidgetKind::Button` under `id`, and gives `eye_dim` for a "may draw, does not draw now" state. The three copies (`setup_panel.rs` `model_eye`, `toolpath_panel.rs` `draw_eye`, `toolpath_row_controls.rs:30-45`) call it. No other file holds an eye glyph.
- Models rail row (`setup_panel.rs` `draw_models_row`): a trailing eye writes `registry::set_overlay(state, "model", on)`. The per-model eyes stay (`UiCommand::SetModelVisibility`).
- Stock rail row (`draw_stock_row`): the eye reads `registry::stock_display(state) != StockDisplay::Off` and writes `registry::set_stock_display` (Off, or Box).
- `resource_row` (setup_panel.rs:444) gets an `Option<Trailing>` argument for the eye, drawn left of the menu square. Ids: `rail.setup.models.eye`, `rail.setup.stock.eye`.
- Obstacles and Pins: the rail has no such rows today [C setup_panel.rs `draw` 66]. Decided (lead ruling L1): the eye goes on the inspector section header of each (`properties/obstacles.rs` `draw_list` `SectionHeader`, `properties/pins/mod.rs` `draw`), through `registry::set_overlay("obstacles" | "alignment_pins")`. `SectionHeader` gets a trailing slot.
- Toolpath rows (`toolpath_panel.rs` `draw_toolpath_card`): the eye always draws (delete the `if state.viewport.show_all_toolpaths` guard at :692). It sends `UiCommand::ToggleToolpathVisibility(tp_id)`. Meaning: "this toolpath may draw". The draw rule stays `state/viewport.rs` `toolpaths_to_draw` (`visible && has_result && (show_all || selected)`). A visible row that does not draw now (not selected, Show all off) paints `eye_dim`; hover: "Draws when selected, or with Show all."
- "Show all": one eye toggle right of "Generate all" in `draw_generate_all` (toolpath_panel.rs:490), id `rail.toolpaths.show_all`, sends `UiCommand::ToggleShowAllToolpaths`. It is the `all_toolpaths` row. Multi-setup headers get no second copy (the flag is global).
- `card_menu` Hide / Show shows always (delete the guard at :1012). `toolpath_row_controls.rs` drops its guard too.
- The H key (`actions.rs` `enabled`, `ToggleSelectedVisibility`) loses the refusal "Switch on Show all toolpaths first…" (P5 owns `actions.rs`).

### 2.3 Inspector map rows (P3)

- New `ui/properties/map_row.rs`: `pub struct MapView { id: &'static str, state: RowState, toggle: bool }`, `pub fn map_view(state: &AppState, id) -> MapView` (reads `registry::row(id)` and `panel::RowState::of`), `pub fn draw_map_row(ui, view: &mut MapView, value: &str)`. It replaces `ReachView` (properties/mod.rs:~1977) and `draw_reach_row` (tabs/geometry.rs:556). The apply after the frame calls `registry::set_overlay` (one write path; `toggle_overlay` for an off switch).
- The row is a `PropRow` "Show on model" with the value text and ONE action. The action by `RowState`:
  - `Showing` / `Stale`: "Hide". `Off` and ready: "Show".
  - `NeedsCompute { action }`: the action of the row (`OverlayAction`), never a greyed Show. `EnableRestAnalysis` opens the existing confirm (`state.overlays.rest_confirm`, `panel::draw_rest_confirm` stays); `OpenPlanner` opens the planner; `GenerateAll` reads "Generate".
  - `Computing`: "computing…" text, no action. `Failed`: "Retry" (`panel::run_recovery`). `Blocked`: no action; the reason is the hover.
- Where each row draws:

| id | Tab / place | Op kinds (show the row only when) |
|---|---|---|
| `reach_map` | Geometry tab, where `draw_reach_row` is (geometry.rs:56) | `op_type().supports_reach_map()` [C core catalog.rs:769] |
| `rest_heatmap` | Passes tab, head of the rest disclosure (passes.rs:241); the disclosure shows for every op | every op (any op can attach a rest grid, registry hover at :1360) |
| `area_regions` | under "Region order" (`operations/surface_3d.rs:351`) | `OperationConfig::Adaptive3d` with `RegionOrdering::ByArea` |
| `tier_map` | `multitool_planner.rs`, the status / preview block (:698) | the planner window is open |
| `pin_ghost` | `properties/pins/mod.rs` `draw`, under the status line | a pin pair exists |

- The `context` rail (`context_rail.rs`) goes in P6: its eight context rows each have one of these homes or a SimDock home.

### 2.4 The legend (P4; closes F19)

- A chip is a button. A click toggles `state.overlays.legend_open: Option<&'static str>` (the chip key). One popover at a time, area `legend_rail::POPOVER_AREA_ID` (moved from `viewport_overlay.rs`, with `close_on_outside_click`).
- Popover content:
  - **Moves** (when moves draw): Cutting moves, Rapids (checks), Colour `choice::pick` Palette / Engagement / Advance per tooth (`move_colour_*` radio), the span checks under Palette only, Entry markers, Tool-profile ghost, then the full key (today's hover detail).
  - **Collisions**: the check `collisions` and the key.
  - Every other chip (Reach, Rest, Tier map, Area regions, Deviation, By height, Height planes, Selection, Stock materials): the full key and one "Hide" that switches the row off through `registry::set_overlay`. The choice itself lives in its home.
- Chip ids: `legend.chip.<key>` and `legend.<key>.<row id>` in the popover (Scope "legend").
- The chip paints its scale inline (F19): `chip_swatch` (legend_rail.rs:592) draws the ramp; new `chip_ends(legend) -> Option<(String, String)>` gives the two end labels from the SAME source as `scale_key` (:1081). Deviation: the two labels of `ramp("Over-cut −1 mm", "+1 mm remaining")` (:1154) shortened by one function to "−1 mm" and "+1 mm". Rest: threshold and p95. Engagement: "0 %", "150 %". By height: "low", "high". Reach keeps its `≤ x %`. Advance per tooth: the five swatches, no ends.
- Folded form: ONE line. The chips draw in one horizontal row with no wrap. When they do not fit `LEGEND_MAX_WIDTH` (300, legend_rail.rs:55), the rest fold into one "+n" chip that opens a popover list of the folded chips. The fold button (`FOLD_GLYPH`) and `legend_collapsed` stay.
- Placement: `LegendPlacement::new` (91-129) stays. With one line, the legend height is one chip row, so it never covers more than the dock band height above the dock.
- Escape order: `rest_confirm`, then `legend_open`. `OverlayPanelState::takes_escape_first` = `rest_confirm || legend_open.is_some()`.

### 2.5 The dock (P6)

The bar, left to right, each control with a label (`text::label` before it):

| Workspace | Controls |
|---|---|
| Setup, Toolpaths | "Look" Wireframe · Shaded · Edges; "Stock" Off · Box · Solid; Grid; "Guides ▾" |
| Simulation | "Stock" Off · Box · Solid; Grid; "Guides ▾"; then the SimDock block: "Simulated stock" (check, the opacity slider `panel::draw_stock_opacity` as its child), "Colour" Solid · Deviation · By height (`choice::pick`), "Tool deflection", "Generator steps" (with "Active step" as its child) |
| Readiness | no dock (every id is refused there [C registry.rs `apply_overlays`]) |

- Look is not drawn in Simulation (it is refused there [C `display_mode_refusal` 655]); so every dock control works. With no 3D model, Look is not drawn.
- "Guides ▾" is `automation::menu_button` (id `dock.guides`) with one check per Guides row in `listed_in(workspace)`, drawn by `panel::draw_row` (state, reason hover).
- The bar is `horizontal_wrapped`, at most two lines at 320 pt. Height budget: the test `the_dock_keeps_its_height_budget_at_320_by_600_g_vpstate` keeps its number.
- "Cancel all jobs" moves to `status_bar.rs`, right of the lane chips, shown while any lane runs. It keeps the id `overlay_cancel_all` and sends `UiCommand::CancelCompute(NoArgs)`. `status_bar::draw` takes `events: &mut Vec<AppEvent>` (three callers, app.rs:611/653/741). Delete the second button in `panel::computing_line`.
- Delete `compute_activity` (viewport_overlay.rs:394).

### 2.6 The View menu (P5)

- New `ActionId::OverlayRows`, one table row `ActionRow::new(A::OverlayRows, M::View, "Display", NO_KEYS, S::Viewport)` after "Next stock colour". `menu_items` (actions.rs:1090) expands it, as it expands `ExportSetup`: one submenu per `DockGroup` (caption: `DockGroup::caption`, else "Scene", "Paths", "View"), one item `ActionId::Overlay(row.id)` per row with `row.listed_in(state.workspace)`, in `ROWS` order. The item label is `row.label` (no id text).
- `checked(Overlay(id))` = `RowState::of(state, row).draws()` (was the flag [C actions.rs:1018]). A row that cannot draw is unchecked.
- `enabled(Overlay(id))` = Ok when the row is ready or draws; else Err(`precondition().reason()` or the live reason). The reason is the hover (`on_disabled_hover_text`), never a second line.
- The keyed rows S, P, R, X stay in the table with `MenuId::None` (keys only). The generated item shows their key with `shortcut_text` (lookup by `ActionId`).
- Delete `ActionId::ViewportOptions`, its row (key O), and `ViewAction::ToggleViewportOptions` (:1328).
- Ids: `menu.view.display`, `menu.view.display.<group>`, `menu.view.display.<group>.<slug(label)>` [I: the slug rule of Stage 3].

### 2.7 F20 and F23 (P7)

- F20 owner: `state::camera::frame_work(state, how)` replaces `fit_to_first_model` at all its call sites (app.rs:527, app/input.rs:43/328/640/655, app/mcp/project.rs:809, `fit_selection`). It frames the union of the stock box and every model box. New call: `app/mcp/commands/import.rs` after a model import (today no fit there [C: no `camera` or `fit` text in the file]). The GUI import keeps its fit (input.rs:35-45), through `frame_work`.
- `render/camera.rs` `fit_pose` (:306, `distance: extent * 1.8`) becomes `frame_pose(min, max, frame: FitFrame)`: the bounding-sphere radius over `sin` of the limiting half angle (`fov` [C :109] and the aspect), and a target shift so the box centre falls on the centre of the free rect. `FitFrame { aspect, free: egui::Rect in 0..1 units }`; `FitFrame::FULL` where no viewport is known.
- `state.viewport.free_rect`: written each frame by `app/viewport.rs`: the viewport rect minus the band from the dock top down, minus the Simulation timeline when it overlays. Derived each frame, never edited.
- First result: when the first toolpath result after a load or import lands and the result bounds are not inside the free rect, `frame_work` runs once (owner: `app/viewport.rs`, one bool `framed_since_load` on `ViewportState`, reset by load and import).
- F23 today [C]: (a) `reach_map` default ON in Toolpaths (`toolpaths_only_default`, registry.rs:397, used at :1469 row); (b) `switch_workspace` (:2121) and a select call `state::pick::engage_pick_for_focus` (pick.rs:147), which starts pick mode for a selected toolpath with a selection or boundary source; (c) the rest, tier and area maps start only by a toggle.
- F23 rule: nothing draws or engages by itself. `reach_map` default becomes `no_default` (operator ruling O1). Pick mode starts from the Geometry tab "Pick" control or a pick-bar act only; `engage_pick_for_focus` keeps only its "end the mode" half (operator ruling O2).

### 2.8 Words

Reasons and hovers that name a deleted surface change (lead ruling L2): `CURVES_OFF` (:161) "switch on Curves and edges (Guides)"; :1365 and :1512 "clears the Reach colour" / "clears the Rest colour"; :1386 "run a preview from the multi-tool planner"; :1486 "switch the model eye on"; `apply_overlays` unknown id "see the View menu ▸ Display". `toolpath_row_controls.rs:75/101`, `toolpath_panel.rs:1096/1114` "hidden globally (Overlays ▸ Toolpath ▸ …" become "Cutting moves is off (legend ▸ Moves)". The ids and the refusal mechanism do not change. The MCP descriptions `rs_cam_mcp/src/server.rs:1317` ("All viewport options") and :1368 ("dock Scene section"), and the `set_ui_view` text in `mcp_server.rs:2108` and `get_ui_widgets` example `dock.more` (:638) change; regenerate `tests/snapshots/mcp_wire_surface.json` with a two-line description diff.

## 3. Edit list (in order)

Gate after each step: (a) the named sentries, (b) `timeout 900 scripts/cargo_lane.sh test -p rs_cam_viz -q --lib`, (c) `scripts/cargo_lane.sh clippy -p rs_cam_viz --all-targets -- -D warnings`. Known flake: `compute::worker::tests::with_no_settings_the_budget_is_half_of_the_system_memory` hung 2 runs in 9 (FIX_PLAN.md); rerun once, then report.

1. **P1 the eye kit and the glyph scan.** Add `components/eye.rs`, register it in `components/mod.rs`, add `EYE_SHOWN`, `EYE_HIDDEN` to `tokens.rs`. Widen `components/glyph_tests.rs` `sources()` to all of `src/ui/` (it reads `components/`, `properties/`, `tokens.rs` only today). If the scan finds the missing glyph of "Toolpath * Plan…", fix that literal. Gate: `--lib` (`every_painted_glyph_is_in_the_loaded_fonts`), `panels_read_the_token_module_up1`.
2. **P2 eyes.** §2.2. Gate: `viewport_draws_selected_only_wp27`, `every_object_has_one_eye_e6` (new), `rail_row_menus_stage2`, `the_inspector_draws_only_kit_rows_w6`, `ui_string_hygiene`.
3. **P3 inspector map rows.** §2.3. Gate: `reach_overlay_p5`, `area_regions_overlay_by_area`, `a_map_row_sits_beside_its_setting_e6` (new), `the_inspector_draws_only_kit_rows_w6`.
4. **P4 legend switches.** §2.4. Gate: `the_dock_states_read_live_state_g_vpstate` (its `_g_legend` tests), `a_legend_chip_is_its_switch_and_shows_its_scale_e6` (new).
5. **P5 the View menu.** §2.6 and the H refusal of §2.2. Rewrite `the_viewport_dock_reaches_every_option_g_vpdock` (§4). Gate: it, `the_menus_read_one_action_table_s3`, `the_shortcut_window_scrolls_and_lists_each_key_once_s3`, `escape_never_changes_the_workspace_r5`, `overlays_registry`.
6. **P6 the dock and the deletions.** §2.5 and §E4. Gate: `overlays_registry`, `the_dock_states_read_live_state_g_vpstate`, `the_viewport_dock_reaches_every_option_g_vpdock`, `controller::tests::smoke` (in `--lib`), `command_surface_completeness`.
7. **P7 F20, F23 and the words.** §2.7, §2.8. Gate: `mcp_wire_surface_pin`, `overlays_registry` (`reach_owns_the_model_surface_default…` changes per O1), `pick_mode_picks_by_kind_p4_5`, `a_view_preset_gives_one_view_by_key_and_by_mcp_cam9`, `a_box_selects_visible_items_only_sel5`, `an_arc_move_draws_on_its_arc_r_arc`, `the_tab_editor_writes_one_step_per_act_p4_6`, `open_guard_asks_before_discarding_g_openguard`, `the_work_is_framed_in_the_free_area_e6` (new), then `-p rs_cam_mcp -q`.

| Part | Owns (paths under `crates/rs_cam_viz/` unless named) | Size [I] |
|---|---|---|
| P1 | `src/ui/components/eye.rs` (new), `src/ui/components/mod.rs`, `src/ui/tokens.rs`, `src/ui/components/glyph_tests.rs`, `src/ui/components/CLAUDE.md` | +90 / -5 |
| P2 | `src/ui/setup_panel.rs`, `src/ui/toolpath_panel.rs`, `src/ui/toolpath_row_controls.rs`, `src/ui/properties/obstacles.rs`, `src/ui/properties/pins/mod.rs`, `src/ui/components/section.rs`, `tests/every_object_has_one_eye_e6.rs` (new) | +220 / -80 |
| P3 | `src/ui/properties/map_row.rs` (new), `src/ui/properties/mod.rs`, `src/ui/properties/toolpath_panel/tabs/geometry.rs`, `src/ui/properties/toolpath_panel/tabs/passes.rs`, `src/ui/properties/operations/surface_3d.rs`, `src/ui/multitool_planner.rs`, `tests/a_map_row_sits_beside_its_setting_e6.rs` (new) | +260 / -110 |
| P4 | `src/ui/overlays/legend_rail.rs`, `src/state/overlays.rs` (add `legend_open`), `tests/the_dock_states_read_live_state_g_vpstate.rs` (legend tests), `tests/a_legend_chip_is_its_switch_and_shows_its_scale_e6.rs` (new) | +330 / -60 |
| P5 | `src/ui/actions.rs`, `tests/the_viewport_dock_reaches_every_option_g_vpdock.rs` | +200 / -420 |
| P6 | `src/ui/viewport_overlay.rs`, `src/ui/overlays/panel.rs`, `src/ui/overlays/context_rail.rs` (delete), `src/ui/overlays/mod.rs`, `src/state/overlays.rs` (deletions), `src/app/viewport.rs` (drop `draw_catalogue`), `src/app/input.rs` (Escape), `src/ui/status_bar.rs`, `src/app.rs` (status bar callers), `src/controller/tests/smoke.rs`, `tests/overlays_registry.rs`, `tests/the_dock_states_read_live_state_g_vpstate.rs` (More tests), `src/ui/overlays/CLAUDE.md`, `src/ui/CLAUDE.md`, `FEATURE_CATALOG.md` (repo root) | +180 / -1,100 |
| P7 | `src/ui/overlays/registry.rs`, `src/state/camera.rs`, `src/render/camera.rs`, `src/state/viewport.rs`, `src/state/pick.rs`, `src/app/viewport.rs`, `src/app/input.rs`, `src/app.rs`, `src/app/mcp/project.rs`, `src/app/mcp/commands/import.rs`, `src/mcp_server.rs`, `crates/rs_cam_mcp/src/server.rs`, `tests/snapshots/mcp_wire_surface.json`, `tests/the_work_is_framed_in_the_free_area_e6.rs` (new) | +260 / -60 |

Uniqueness check: 59 file lines; `sort | uniq -d` gives five: `src/state/overlays.rs` (P4, P6), `tests/the_dock_states_read_live_state_g_vpstate.rs` (P4, P6), `src/app/viewport.rs`, `src/app/input.rs`, `src/app.rs` (P6, P7). Each pair runs in sequence, one implementer each; the later part starts from the committed earlier one. No other file is in two parts.

Doc updates per part: P1 `components/CLAUDE.md` file line for `eye.rs`. P6 `ui/overlays/CLAUDE.md` (the files list: drop `context_rail.rs` and the catalogue; the invariants: "one home per row, plus a View menu row"; "every dock control works"); `ui/CLAUDE.md` is at 4,000 characters now [C `wc -c`], so P6 replaces the `viewport_overlay.rs` file-map words and adds no line; `FEATURE_CATALOG.md` line 229 (dock and catalogue) is rewritten, line 247 drops "More's View section" and "the catalogue". P7 `FEATURE_CATALOG.md` is not in P7: P6 writes the F20/F23 sentence from §2.7 too.

Captures the lead takes after each part (1400 x 700, `screenshot_gui`, GUI built from HEAD): P2 Setup rail and a two-toolpath rail with one hidden; P3 Geometry tab of a Scallop, Passes tab, a By Area 3D Adaptive, the planner; P4 Toolpaths with the Moves popover open, Simulation with Deviation on (the chip shows "−1 mm … +1 mm"); P5 View ▸ Display open in Toolpaths and Simulation; P6 the dock in each workspace and at a 320 pt viewport, the status bar during a generate; P7 `j6_01` reproduced (open a 40 mm model): the stock box and the model sit inside the free area.

## 4. Sentries and injections

New tests:
- `every_object_has_one_eye_e6`: harness frames of the Setup rail and the toolpath rail. Each of `rail.setup.models.eye`, `rail.setup.stock.eye`, `rail.toolpaths.<i>.eye`, `rail.toolpaths.show_all` is recorded with `show_all_toolpaths` off; a click on a toolpath eye flips `rt.visible`; a source scan finds `\u{1F441}` only in `tokens.rs` (anchor: one hit there).
- `a_map_row_sits_beside_its_setting_e6`: for each of `reach_map`, `rest_heatmap`, `area_regions`: a qualifying op records the row on its tab; a non-qualifying op (a Pocket for Reach, a 3D Adaptive with Global order for regions) records no row; with no rest grid the row action is "Compute rest…" and no greyed "Show".
- `a_legend_chip_is_its_switch_and_shows_its_scale_e6`: with moves drawn, a click on `legend.chip.moves` sets `legend_open`; a click on `legend.moves.rapids` flips `show_rapids`; with Deviation on in Simulation, the painted text of the chip holds "−1 mm" and "+1 mm"; with 12 chips at 1400 x 700 the legend rect height is one chip row.
- `the_work_is_framed_in_the_free_area_e6`: a 40 x 40 x 20 box model with stock; after `frame_work` with a free rect of the lower 0.2 band removed, the 8 projected stock corners lie inside the free rect; after an MCP `import_model` the camera target is the box centre (not 0,0,0).
- `the_viewport_dock_reaches_every_option_g_vpdock` (rewrite): for each workspace, the union of the generated View ▸ Display items equals `rows().filter(listed_in)`; every row is `listed_in` at least one workspace; each id has exactly one primary home in a test table that mirrors §2.1 and a source anchor in that home's file; no `menu.view.display.*` label contains `_`; the `ViewportOptions` row and the O key are gone; the context rail test and the More tests go.

Injections that must go red:
1. Put back `if state.viewport.show_all_toolpaths {` around `draw_eye` in `draw_toolpath_card` → `every_object_has_one_eye_e6`.
2. Make `checked(Overlay(id))` return `(row.get)(state)` again → `the_viewport_dock_reaches_every_option_g_vpdock` (Reach "checked and greyed" case).
3. Drop the `ByArea` guard so the regions row shows for Global order → `a_map_row_sits_beside_its_setting_e6`.
4. Return `None` from `chip_ends` for `Legend::Deviation` → `a_legend_chip_is_its_switch_and_shows_its_scale_e6`.
5. Put back `distance: extent * 1.8` in `frame_pose` → `the_work_is_framed_in_the_free_area_e6`.
6. Add a literal `"\u{22EF}"` in `viewport_overlay.rs` → `every_painted_glyph_is_in_the_loaded_fonts` (P1 widened scan).
7. Skip the generated Display item for `orientation_gizmo` → `the_viewport_dock_reaches_every_option_g_vpdock`.

## 5. Stop rules

Stop and report to the lead when:
- A part needs a file that another part owns, other than the five sequenced files of §3.
- An overlay id, a flag path or the refusal mechanism of `set_ui_view overlays` must change, or `mcp_wire_surface_pin` shows a diff other than the descriptions of §2.8.
- A registry row needs a second owner of its reason (a reason typed outside `registry.rs`).
- A home needs a stored computing, stale or failed flag (the row state is derived each frame).
- A pick test of the P7 gate moves by more than its own tolerance after `frame_pose` (the test then pins a camera, not a pick; report it).
- `ui/CLAUDE.md` goes over 4,000 characters.
- An `automation::` id outside §E5 changes.
- egui closes the "Guides ▾" menu on each check click and this makes the menu unusable (then the lead decides a popover).

## Rulings

Lead rulings 2026-12-15 (the operator approved the direction "a control lives with the thing it changes" and is away):
- L1 yes. L2 yes (state the changed texts in the commit). L3 yes. L4 yes.
- L5 (new): the "Moves" legend chip shows whenever a toolpath result can draw in the workspace, also with Cutting moves and Rapids both off (then it paints dim). A chip that goes away when its own switch goes off leaves no way back.
- O3 is inside the approved plan (FIX_PLAN Stage 6 item 3: a load and a generate frame the work): yes.
- L6 (capture of P2, `s6_p2_rails_zoom.png`): the "Show all" eye beside Generate All paints the hidden glyph (a struck circle) when Show all is off; it reads as a cancel button. It becomes a labelled two-value row under Generate All, "Draw: Selected | All" (`choice::pick`, the kit rule for two values; the words of the old popup). P4 builds it (extra item).
- L7 (P3): ONE row per map: the label is the map name, the value is its reading, the one action is "Show on model" / "Hide" or the compute action. This replaces the "Show on model" row label of §2.3.
- L8 (P4 capture, `s6_p4_simulation_legend.png`): legend chip order: the chips that paint a scale first, then "Moves", then the rest. The first chip never folds, so a scale stays on the legend line in a narrow window (F19). "Moves" stays reachable through "+n" (L5).
- L9 (P5 capture, `s6_p5_view_display_paths.png`): View ▸ Display shows eight submenus, and "View" and "Obstacles" hold one item each. Rule: a group with one listed row draws that row as a direct item of Display, with no submenu. To build after P6 (the lead, or P7).
- L10 (P6 capture, `s6_p6_simulation.png`): in Simulation the dock draws its simulation block as five stacked rows; the dock covers the lower third of the viewport. §2.5 says at most two lines. Rule: line 1 "Stock … | Grid | Guides", line 2 "Simulated stock [opacity] | Colour Solid · Deviation · By height | Tool deflection | Generator steps" (the child "Active step" beside its parent when the parent is on). A test pins the dock height in Simulation at 1400 × 700. P7a builds it.
- O1 and O2 reverse earlier operator requests. They WAIT for the operator. P7 builds F20 and the words only; it does not change the Reach default and it does not change `engage_pick_for_focus`.


Lead (design):
- L1 Obstacles and Pins eyes go on their inspector section headers, not new rail rows. Default: yes. Alternative: two new rail rows "Obstacles", "Alignment pins" with a count and an eye.
- L2 Reword the eight reason and hover texts of §2.8 that name deleted surfaces (the brief says the reasons do not change; the texts would be false). Default: reword; ids unchanged.
- L3 The stock colour home is the SimDock, and its legend chip holds the key and "Hide" (back to Solid). Default: yes.
- L4 The View menu lists only rows `listed_in` the workspace (a Simulation layer is absent in Toolpaths, not greyed). Default: yes.

Operator (scope):
- O1 Reach stops starting by itself in Toolpaths (it was the operator's P5 ask "show the reach map when ANY finishing op is selected", registry.rs comment at the row). Default: off; the Geometry tab row turns it on.
- O2 Selecting a toolpath no longer starts pick mode. Default: yes.
- O3 The first result after a load or import moves the camera once when the result is outside the free area. Default: yes.

## Evidence (for the lead)

### E1 Premise

The item still pays [C, M]:
- `ROWS` holds 41 rows (registry.rs:742-1850). The More popover lists 12 / 28 / 29 per workspace (FEATURE_CATALOG.md:229, R6 text). The catalogue lists all 41 with each code id as visible text (`panel.rs` `catalogue_body` 936).
- `m70_viewport_more.png` [M]: Reach greyed with "— select a finishing operation", Rest greyed, a [Compute rest...] button and "Your choice is kept. The surface draws plain." in a view list.
- The catalogue footer reads `registry::rows().len()` and `non_default_count`, not the filtered count (`panel.rs` `catalogue_body`) [C]. The fault "the footer count ignores the filter" closes when P6 deletes the footer.
- "Reach selected and greyed": `actions.rs` `checked` returns the flag (:1018) and the catalogue and More draw the flag beside the precondition [C]; §2.6 reads `draws()`.
- The `*` glyph: the tier-map reason is "run a preview from Toolpath \u{25B8} Plan multi-tool finishing\u{2026}" (registry.rs:1386). The glyph scan does not read `ui/overlays/` (glyph_tests.rs `sources`) [C]. Cause not verified [I]; P1 widens the scan, P7 rewords the text.
- F19 [M `j4_02_deviation_navigate.png`]: the chip "Stock deviation ▾" has no number. The scale exists only in the hover detail (`scale_key` :1154) [C].
- F20 [M FINDINGS.md:368-378]: distance 72 mm for a 40 mm model = `extent * 1.8` (render/camera.rs:313) [C]; it ignores the fov and the dock band. After an import the camera stayed at the start pose: the MCP import route has no fit (`app/mcp/commands/import.rs`) [C].
- F23 [M IA_FINDINGS.md, `j2_01_after_edit_stale.png`, `j5_03_toolpaths_two_setups.png`]: Reach "≤ 9.0 % unreachable !" on a selected Scallop; "Picking ▸ Selection" on a selected Pocket. Sources in §2.7 [C].
- F30 [M IA_FINDINGS.md]: "Off | Box | Solid" has no label; "Cancel all jobs" sits in the dock (`viewport_overlay.rs` `compute_activity` :394, id `overlay_cancel_all` :413) [C].

### E2 The 41 ids

Today: Bar = dock bar (`BAR_ROWS` viewport_overlay.rs:70 or `draw_stock_display`); More:<group> = the More popover; Ctx = also on the context rail; all are also in the catalogue. WS: S Setup, T Toolpaths, M Simulation (from `RowScope` [C]). "Cannot draw" = the behaviour in the new home.

| id | Label today | Today | New home | WS | Cannot draw |
|---|---|---|---|---|---|
| grid | Grid | Bar | Dock | S T M | always draws |
| model | Model | More:Model | Eye (Models row) | S T | — |
| stock_box | Stock — box | Bar (Stock) | Eye + Dock Stock | S T M | — |
| stock_solid | Stock — solid | Bar (Stock) | Dock Stock | S T M | — |
| origin_axes | Origin axes | More:Scene | Guides | S T M | — |
| datum | Datum crosshair | More:Scene | Guides | S T M | — |
| obstacles | Obstacles | More:Obstacles | Eye (inspector header) | S T M | — |
| alignment_pins | Alignment pins | More:Pins | Eye (inspector header) | S T M | — |
| flip_axis | Flip axis | More:Pins | Guides | S T M | unchecked, reason hover |
| pin_ghost | Wrong-orientation ghost | More:Pins, Ctx | Inspector (pins) | S T M | row hidden without pins |
| curves | Curves and edges | More:Scene | Guides | S T M | — |
| selection_outline | Selection outline | More:Scene | Guides | T | absent outside T |
| selection_states | Drawing states | More:Scene | Guides | S T M | disabled, "needs curves" hover |
| open_path_ends | Open path ends | More:Scene | Guides | S T M | as above |
| orientation_gizmo | View cube | More:View | Menu | S T M | — |
| all_toolpaths | All toolpaths | More:Paths ("Draw") | Eye (Show all) | T M | — |
| cutting_moves | Cutting moves | Bar, key P | Legend Moves | T M | no chip without a result |
| rapids | Rapids | Bar, key R | Legend Moves | T M | as above |
| entry_markers | Entry markers | More:Paths | Legend Moves | T M | disabled, "select a toolpath" |
| height_planes | Height planes | More:Paths | Guides | T M | disabled, reason hover |
| tool_profile_ghost | Tool-profile ghost | More:Paths | Legend Moves | T M | disabled, reason hover |
| span_entry | Spans: Entry | More:Paths (Palette) | Legend Moves (Palette) | T M | shown under Palette only |
| span_lead_out | Spans: Lead-out | same | same | T M | same |
| span_link_bridge | Spans: Link bridge | same | same | T M | same |
| span_dressup | Spans: Dressup | same | same | T M | same |
| rest_heatmap | Model colour: Rest | More:Model, Ctx | Inspector (Passes) | T | action "Compute rest…" |
| tier_map | Tier map | More:Model, Ctx | Inspector (planner) | T | action "Plan…" / reason |
| area_regions | By Area regions | More:Model, Ctx | Inspector (Region order) | T | row only for By Area; "Generate" |
| boundary_outline | Boundary outline | More:Scene | Guides | S T M | disabled, reason hover |
| reach_map | Model colour: Reach | More:Model, Ctx | Inspector (Geometry) | T | row only for `supports_reach_map`; "Retry" on failure |
| simulated_stock | Simulated stock | More:Stock | SimDock | M | disabled, "run a simulation" |
| stock_colour_solid | Stock colour: Solid | More:Stock | SimDock Colour | M | — |
| stock_colour_deviation | Stock colour: Deviation | More:Stock, Ctx | SimDock Colour | M | segment disabled, reason hover |
| stock_colour_by_height | Stock colour: By height | More:Stock | SimDock Colour | M | as above |
| move_colour_palette | Move colour: Palette | More:Paths | Legend Moves | T M | — |
| move_colour_engagement | Move colour: Engagement | More:Paths | Legend Moves | T M | segment disabled, reason hover |
| move_colour_advance_per_tooth | Move colour: Advance / tooth | More:Paths | Legend Moves | T M | as above ("needs a simulation") |
| collisions | Collisions | Bar, key X | Legend Collisions | S T M | no chip with no report; the check runs from Simulation ▸ Check holder clearance |
| tool_deflection | Tool deflection | More:Tool, Ctx | SimDock | M | disabled, reason hover |
| generator_steps | Generator steps | More:Paths, Ctx | SimDock | M | disabled; "Record…" stays in Run order (`sim_op_list.rs:115`) |
| active_step_highlight | Highlight active step | More:Paths | SimDock (child) | M | shown under Generator steps only |

Count: 41 rows; each has one primary home [C registry labels via `awk` over `ROWS`].

### E3 Work commands that leave the view list

| `OverlayAction` | Button today | Home that stays [C] |
|---|---|---|
| RunCollisionCheck | "Run check", "Run check & show" | `actions.rs:447` Simulation ▸ Check holder clearance |
| OpenPlanner | "Plan…" | `actions.rs:387` Toolpath ▸ Plan multi-tool finishing…, and the tier_map row action |
| GenerateAll | "Generate all", "… & show" | Toolpath ▸ Generate all; the area_regions row action |
| RecordGeneratorTrace | "Record, re-generate & show" | `sim_op_list.rs:115` |
| EnableRestAnalysis | "Compute rest…" | the rest_heatmap row action (confirm kept) |

`panel::request_compute`, `preferred_mode`, `record_pending_show` and `settle_pending_show` stay for the inspector row actions that compute and then show [C panel.rs 497-618].

### E4 Deletions (P6)

| File | Item |
|---|---|
| `viewport_overlay.rs` | `draw_more` 457, `more_rows` 527, `more_rows_in_group` 611, `draw_dock_group`, `colour_block` (caption :713), `PATHS_PLACED` 718, `paths_group` 736 (hint "Per operation: eye, C and R…" :824), `catalogue_line` 370, `compute_activity` 394, `section_suffix` 142, `BAR_ROWS` 70 (the dock lists its controls in code; the sentry mirrors §2.1), the "More ▴" button |
| `overlays/panel.rs` | `draw_catalogue` 902, `catalogue_body` 936, `matches_filter` 870, `section_title` 889, `CATALOGUE_WIDTH`, the second Cancel in `computing_line` |
| `overlays/context_rail.rs` | the file |
| `state/overlays.rs` | `CatalogueFilter` 93, `open`, `more_open`, `catalogue_query`, `catalogue_filter`, `toggle_more`, `close_more`; `close_one_for_escape` closes `rest_confirm`, then `legend_open` |
| `overlays/registry.rs` (P7) | `non_default_count` 2212 and its doc (:2093) |
| `app/viewport.rs` | the `panel::draw_catalogue` call (:897) |
| `app/input.rs` | `escape_closes_a_viewport_surface` (:575) reads `legend_open` instead of `open` |

`MIN_VIEWPORT_WIDTH` (panel.rs) stays: `the_viewport_keeps_a_minimum_width` (overlays_registry.rs:962) reads it.

### E5 Automation ids

| Change | Ids |
|---|---|
| Deleted | `dock.more`, `dock.more.*`, `viewport_catalogue`, `catalogue.*`, modal "All viewport options", `dock.cutting_moves`, `dock.rapids`, `overlay_collision_check`, `viewport_context_rail` chips |
| Moved, id kept | `overlay_cancel_all` (status bar) |
| Kept | `dock.grid`, `display_mode.*`, `stock_display.*`, `compute_rest_confirm`, `viewport_legend` area |
| New | `rail.setup.models.eye`, `rail.setup.stock.eye`, `rail.toolpaths.<i>.eye`, `rail.toolpaths.show_all`, `<obstacles header>.eye`, `<pins header>.eye`, `<tab>.show_on_model` per map row, `legend.chip.<key>`, `legend.<key>.<row id>`, `dock.guides`, `dock.guides.<row id>`, `dock.simulated_stock`, `dock.stock_opacity`, `dock.stock_colour.<solid|deviation|by_height>`, `dock.tool_deflection`, `dock.generator_steps`, `dock.active_step_highlight`, `menu.view.display.*` |

Callers to update: `controller/tests/smoke.rs:39-40` (keep `overlay_cancel_all`; replace `overlay_collision_check` with `dock.grid`); `mcp_server.rs:638` example `dock.more` → `dock.guides`. The exact scope prefix of each new id is [I]; the implementer lists the ids from a harness frame and writes them into the stage report.

### E6 Sentries that pin the dock, the catalogue or the legend [C rg]

- `tests/the_viewport_dock_reaches_every_option_g_vpdock.rs` (742 lines, 11 tests): rewritten in P5 (§4).
- `tests/the_dock_states_read_live_state_g_vpstate.rs`: `the_dock_keeps_its_height_budget_at_320_by_600` (888), `a_popover_scrolls_inside_a_short_viewport` (923), `tab_walks_the_bar_in_order_then_more` (951), `an_outside_click_closes_the_popover_and_selects_nothing` (997), `escape_closes_one_surface_at_a_time` (1037) use `more_open` / `open` → P6 retargets them to the legend popover; the `_g_legend` tests (1124-1456) → P4.
- `tests/overlays_registry.rs`: `non_default_count` (698, 893, 1174, 1188), `the_retired_controls_have_no_second_home` (799; pins `fn catalogue_line(` and `overlay_collision_check`), `the_viewport_keeps_a_minimum_width` (962-1030; pins the `draw_catalogue(ui.ctx(), state, events, rect)` text), `reach_owns_the_model_surface_default…` (593, O1) → P6 and P7.
- `tests/reach_overlay_p5.rs`, `tests/area_regions_overlay_by_area.rs` → P3.
- `tests/mcp_wire_surface_pin.rs` + `snapshots/mcp_wire_surface.json` (two description hits) → P7.
- `src/controller/tests/smoke.rs:39-40` → P6.

### E7 Alternatives rejected

- Keep the catalogue as a two-column panel (FIX_PLAN.md Stage 6 item 1): the operator direction of 2026-12-15 replaces it with homes plus the View menu.
- Eye on the setup card for Obstacles and Pins: the card already carries the state dot; a second mark on one card breaks "one mark, one meaning".
- Store a per-op map choice: a stored flag per op adds background state; the registry flag stays global and the inspector row reads it.
- Keep `fit_pose` and add a margin factor: a factor stays wrong when the dock band or the aspect changes; the derivation from `fov` and the free rect has no typed constant.

## Operator rulings on O1 and O2 (2026-12-16) and lead ruling L11

- O1, operator: "I want to keep reach showing, but should be easy to
  disable". Reach stays ON by default in Toolpaths. The `reach_map`
  default does not change. Section 2.7 ("`reach_map` default becomes
  `no_default`") is void.
- O2, operator: agreed. A selected toolpath does not start pick mode, and
  a switch to Toolpaths does not start it. Pick mode starts from the
  "Pick" control of the Geometry tab, the selection section, or MCP. The
  focus rule keeps its "end" half: the mode ends when the focus leaves
  its toolpath or the workspace leaves Toolpaths. This reverses the
  round 4 rule ("a focused toolpath is in pick mode at once").
- L11 (lead, "easy to disable"). State at HEAD [C]:
  - one click hides Reach on the Geometry tab (the Reach row, "Hide");
  - two clicks hide it from the viewport (the "Reach" legend chip, then
    "Hide");
  - the hide does NOT hold: `apply_workspace_defaults` writes the
    Toolpaths default again on each entry, so Toolpaths → Simulation →
    Toolpaths turns Reach on again. The same fault holds for every row
    that a workspace names a default for (the grid, the rapids).
  - Rule: a workspace keeps the operator's value. On exit from workspace
    W, each row whose value differs from `effective_default(W)` goes to
    `kept[W]`. On entry to W the order is: restore `displaced`, apply the
    defaults of W, then apply `kept[W]` through `set_overlay`. `kept` has
    the life of `displaced` (it resets where `displaced` resets).
  - One mechanism for every row; no special case for `reach_map`.
  - Break: a row that the operator changed no longer goes back to its
    default on a workspace round trip.
- Built as Stage 6 P8 (one implementer agent, after Stage 5 P1).
- L12 (lead, 2026-12-16, from the P8 report). File ▸ Preferences ▸ Apply
  shows each overlay default that moved at once in the current workspace
  (`registry::adopt_new_defaults`), and `kept` forgets the row. Without
  the write, the exit from the workspace records the old value on the
  screen as a kept value, and the new default never shows there.
- L13 (lead, 2026-12-16, from the P8 capture). The action of a map row
  that is off reads "Show", not "Show on model". The long label cut the
  reading to "Unreach…" at 340, so the number was not on the screen.
- `kept` has the life of `displaced`: it lives across a project open in
  one session and resets at the next start of the GUI.
