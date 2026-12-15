# Stage 4 design: the Setup workspace

Written 2026-12-16 at HEAD `c4d4421fe`. Designer agent. No code changed.
Source: `FIX_PLAN.md` Stage 4 (lines 110-124). Closes M03, M09, M11, M13,
F29 (part), F22 (part).

## 1. Recommendation

1. Give the three rail rows ONE shape: a click selects; a turning triangle opens a tree; a "+" control carries its label.
2. Give the Machine panel ONE list (the presets, then the library files) in `DropDown`, with "Save as…" and "Manage…" beside it. All library writes go through the existing `UiCommand` doors.
3. Give the tool panel ONE "Save to library" list of catalogs through a new `UiCommand::SaveToolToLibrary`. Delete the "✓ saved" mark.
4. Move "Delete setup" out of the inspector (the setup row menu holds it already). Use ONE right panel id and ONE width for Setup and Toolpaths.
5. Make every scroll bar visible at rest in `tokens::apply_to_style`. Print the Rigidity values with labels and a fixed number of decimals.

## 2. The decided design

### 2.1 Rail rows (`ui/setup_panel.rs`), part P1

- `resource_row` loses its `menu` parameter. It draws one trailing mark only:
  - a row with a tree (Models, Tools) draws a turning triangle with
    `egui::collapsing_header::paint_default_icon(ui, openness, &response)`
    (pub in egui 0.36.2, `collapsing_header.rs:336`) [C]. `openness` is
    `1.0` when the selection opens the tree, else `0.0`. The selection stays
    the only disclosure state. No new flag.
  - a row without a tree (Stock, Machine) draws no mark. A click opens its
    editor in the inspector.
- Delete the consts `CHEVRON` (`setup_panel.rs:44`) and `ELLIPSIS`
  (`setup_panel.rs:47`) [C].
- Delete the Tools "…" menu (`draw_tools_row`, `setup_panel.rs:295-392`) [C].
  Its items move:
  - "+ Add tool": the last line of the open Tools tree. It is one
    `automation::menu_button` with id `rail.setup.tools.add`. The menu holds
    `ToolType::ALL`, the "From library" submenu (as today), a separator and
    "Manage library…" (`AppEvent::OpenToolLibrary`).
  - the empty Tools row keeps `empty_tools_row_event()` (`setup_panel.rs:481`) [C].
- "+ Import model": the last line of the open Models tree. It calls
  `import_model_from_disk(events)` (`setup_panel.rs:281-287`) [C]. Id
  `rail.setup.models.import`.
- "+ Add setup" replaces the bare "+" (`setup_panel.rs:93-104`) [C]. The id
  `rail.setup.add_setup` stays. The label changes from "+" to "+ Add setup".
  The hover text "Add a setup" goes (the label says it).
- One owner: `resource_row` owns the trailing mark. A new private fn
  `add_line(ui, id, label) -> Response` owns the look of a "+" line (kit
  `PropRow::action` is not a fit: the line has no field label) [I].

### 2.2 The Machine list (`ui/properties/machine_panel.rs`), part P2

- ONE row `PropRow::new("Machine")` holds ONE `DropDown` with id
  `machine.list`. Its `show_ui` closure draws:
  1. the header "Presets", then `MachineProfile::presets()` → `apply_machine`
     (`panel_apply.rs:417`) [C], as the `machine_preset` drop-down does today;
  2. the header "Library", then `machine_library::list()` → send
     `AppEvent::ImportMachineFromLibrary(name)` (handler
     `controller/events/model.rs:176`, `import_machine_from_library`) [C].
     The list call moves INTO the closure. The panel reads no directory on a
     closed frame (today `machine_panel.rs:28` reads it every frame) [C];
  3. a separator, then "Manage…" → `UiCommand::OpenMachineLibrary(NoArgs)`.
- The closed face text stays the rule of today: the preset name, or
  "{name} (edited)" (`draw_machine_panel`, `matching_preset_index()`) [C].
- `DropDown::group_header` (`components/drop_down.rs:262`) [C] becomes
  `pub(crate)`. Reason: the panel draws a header inside `show_ui`. `groups`
  (`drop_down.rs:139`) takes eager slices and cannot read the library only
  when open [C].
- The row action "Save as…" (`PropRow::action`) opens one inline row
  `PropRow::new("Name")` with a `TextEdit` and the action "Save". "Save"
  sends `UiCommand::SaveMachineToLibrary(name)` (registry
  `ui_command.rs:771`, handler `model.rs` `save_machine_to_library`) [C].
- `state.panels`: replace `machine_library_name` and
  `machine_library_status` (`state/panels.rs:159-160`) [C] with ONE field
  `machine_save_name: Option<String>`. `None` = the Name row is closed.
  The handler status line (`set_status`) is the only result message.
- Delete in `draw_machine_library_row` (`machine_panel.rs:23-99`) [C]: the
  direct `machine_library::load` + `apply_machine`, the direct
  `machine_library::save`, the wrong `state.gui.mark_edited()` after a file
  save, the `OneLine` status, the ids `preset` and `import_from_library`.
  The fn itself goes; its work moves into the list closure.
- `ui.heading("Machine Setup")` stays (Stage 5 owns the inspector headings).

### 2.3 Rigidity drawer (core `machine/mod.rs`, `machine_panel.rs`), part P3

- Core `RigidityValue` (`machine/mod.rs:103-110`) [C] gains two fields:
  `label: &'static str` and `decimals: usize`. `field` keeps the file key.
  New fn `RigidityValue::display(&self) -> String` =
  `format!("{:.*}", self.decimals, self.value)`. Core owns label and rounding.
- `values()` (`machine/mod.rs:116-130`) [C] fills them:
  - `adaptive_woc_factor`: label "Adaptive stepover", unit "× Ø",
    decimals 2. Reason for 2: the default literal is `0.25`
    (`machine/mod.rs:304`, `impl Default for RigidityProfile`) [C].
  - `force_budget_n`: label "Force limit", unit "N", decimals 1. Reason: four
    core texts print this value with `.1`: `tool_load/depth.rs:446`,
    `tool_load/depth.rs:636`, `tool_load/verdict.rs:1431`,
    `diagnostics/adapters/from_tool_load.rs:848` [C].
- `draw_rigidity_section` (`machine_panel.rs:274-291`) [C] reads
  `row.label` and `row.display()`. It formats no number.
- MCP `inspect_machine` (`app/mcp/project.rs:615-618`) [C] keeps the raw
  keys. No wire break.
- The drawer title `rigidity_title` stays (pinned by
  `the_machine_panel_names_the_rigidity_class_p11c.rs:87-106`) [C]. See Q7.

### 2.4 Tool panel save (`ui/properties/tool.rs`, registry, controller), part P4

- New registry row `UiCommand::SaveToolToLibrary`, args
  `SaveToolToLibraryArgs { catalog: String, tool: ToolId }`, in the
  tool-library block (`ui_command.rs:735-770`) [C], with
  `mcp: Reach::Skip("no wire tool writes the per-user tool library")` and the
  same `cli` Skip as the sibling rows. Reason for a new command: the panel
  calls the core file write `tool_library::add_or_replace_tool`
  (`tool.rs:111`) [C] directly; the machine has a door, the tool has none.
  The args carry the `ToolId`, so the handler reads the PROJECT tool, not the
  draft. Save is enabled only when the draft equals the project tool [I].
- Handler `save_tool_to_library` in `controller/events/model.rs`, beside
  `save_machine_to_library`. It calls `add_or_replace_tool(catalog, tool)`
  (`rs_cam_core/src/io/tool_library.rs:257`) [C], then `set_status`
  ("Saved '{name}' in {catalog}" or "Replaced '{old}' with '{name}' in
  {catalog}", the texts of `tool.rs` today), then
  `refresh_tool_library_snapshot` (`model.rs:101`). An error goes to
  `report_tool_library_error` (`model.rs:115`) [C]. No `mark_edited`.
- The panel row `PropRow::new("Save to library")` holds a `DropDown` id
  `tool.save_catalog`. The closure reads `list_libraries()`
  (`tool_library.rs:105`) [C] only when open. Its last item is
  "New catalog…"; it opens one inline `PropRow::new("Name")`. The row action
  "Save" sends the command. `add_or_replace_to` creates a missing catalog
  (`tool_library.rs:233`) [C], so "New catalog…" needs no second command.
- `state.panels`: replace `tool_catalog_name` and `tool_catalog_status`
  (`state/panels.rs:164-165`) [C] with `tool_save_catalog: Option<String>`
  and `tool_new_catalog: Option<String>`.
- The mark (`tool.rs:57-85`) [C]: delete "✓ saved" (`tool.rs:80`). That
  mark meant "the draft equals the project tool", but the status bar
  "Modified" (`status_bar.rs:161-171`, `gui.dirty`) [C] means "the project
  is not saved". The two words then claim different states (M09). When the
  draft differs, the row reads "● Not applied" with Apply and Revert (Q4).
  When it does not differ, the panel draws nothing.

### 2.5 Setup panel and the one width (`properties/setup.rs`, `app.rs`), part P5

- Delete the inspector Delete control (`properties/setup.rs:59-65`) [C].
  The rail row menu `setup_row_menu` holds "Delete setup…" already
  (`setup_panel.rs` `setup_row_menu`, and `rail_row_menus_stage2.rs`
  `the_last_setup_has_no_delete`) [C].
- Delete the `setup_count` parameter of `properties::setup::draw` and its
  argument at `properties/mod.rs:1700-1709` [C]. The fn then has 7
  arguments. Delete its `#[expect(clippy::too_many_arguments, ..)]`; it
  becomes unfulfilled and fails the lint [I].
- `app.rs`: ONE pub const `INSPECTOR_DEFAULT_WIDTH: f32 = 340.0` beside
  `SIDE_PANEL_MAX_WIDTH` (`app.rs:214`). Source of 340: the R4 operator
  ruling comment at `app.rs:734-744` [C]. Both `draw_setup_layout`
  (`"setup_properties"`, 280.0, `app.rs:595-606`) and the Toolpaths layout
  (`"toolpath_properties"`, 340.0) use ONE panel id `"inspector"` and the
  const. One id gives one stored width, so a drag in one workspace holds in
  the other [I].
- One pub const `RAIL_DEFAULT_WIDTH: f32 = 240.0` for the three left
  literals (`app.rs:600`, `727`, `806`) [C]. No value change (F29 waits, Q6).
- The Simulation right panel stays (Stage 7, Q8).

### 2.6 Scroll bars (`ui/tokens.rs`), part P6

- `apply_to_style` (`tokens.rs:462`) [C] sets:
  `style.spacing.scroll = ScrollStyle { dormant_background_opacity: thin.dormant_background_opacity, dormant_handle_opacity: thin.dormant_handle_opacity, ..ScrollStyle::floating() }`
  with `let thin = ScrollStyle::thin();`.
- Reason: the egui default is `floating()` with dormant opacities `0.0`
  (`egui-0.36.2/src/style.rs:643-653`); `thin()` has `1.0`
  (`style.rs:626-627`) [C]. No number is typed. The allocated width stays
  the `floating()` value, so no panel layout moves [C].
- The `DropDown` popup already caps its height (`drop_down.rs:226-248`,
  `combo`) [C]. The M11 Collet capture predates that cap [I].

## 3. Edit list (order, with a gate after each step)

Gate G = the folder sentries named in the step, then every source-scan test
that names a touched file (list in Evidence E4), then
`cargo test -p rs_cam_viz -q --lib`, `cargo test -p rs_cam_mcp -q`, then
clippy for viz and mcp. Run cargo through `scripts/cargo_lane.sh` with
`timeout`. Each part is ONE implementer.

### P6 first (smallest, no break)
1. Edit `tokens.rs` `apply_to_style`. Add `--lib` test
   `scroll_bars_show_at_rest_s4` in `tokens.rs`. Gate: the new test,
   `panels_read_the_token_module_up1`, G.
2. Capture: Setup workspace, Tools tree open, 1400 × 700. The rail and the
   inspector show a bar at rest.

### P1 rail rows
1. `resource_row`: delete `menu`, add the triangle. Delete `CHEVRON`,
   `ELLIPSIS`. Gate: build of viz tests in step 4.
2. Add `add_line`; add "+ Import model", "+ Add tool", "+ Add setup".
3. Delete the Tools "…" menu.
4. Rewrite `the_setup_rail_is_one_weight_dc4.rs:178-193` (assert no
   `CHEVRON`, no `ELLIPSIS`, `paint_default_icon(` in `resource_row`).
   Edit `rail_row_menus_stage2.rs:509` allowed list: the "more" id becomes
   `"add"` (menu_button local of "+ Add tool") with its submenus.
   Edit `mcp_server.rs:638` example id `rail.setup.tools.more` →
   `rail.setup.tools.add`. Write the sentry (section 4). Gate: dc4,
   rail_row_menus_stage2, e6, f218, g_vpdock, dc1, panelfit, G.
5. Capture: Setup workspace; (a) nothing selected; (b) Tools open; (c)
   Models open; 1400 × 700.

### P2 machine list
1. `group_header` → `pub(crate)`. Gate: component_contracts_up2.
2. Replace the preset row and `draw_machine_library_row` with the one
   list. Replace the two `state.panels` fields. Gate: f218 (anchor
   `AfterPick::LoadGrblSettings` stays), ui09, up2, h2, p11c, G.
3. Re-measure the Machine row cap in `the_inspector_text_is_bounded_ic1.rs`
   (cap 19 today, `ic1.rs:501-512`) [C]. The cap IS the measure (W6); write
   the new count, no margin.
4. Capture: Setup workspace, Machine selected, the list open, 1400 × 700.

### P3 rigidity
1. Core: add `label`, `decimals`, `display()`. Gate:
   `cargo test -p rs_cam_core --lib machine` and viz `--lib`, mcp.
2. Panel reads them. Gate: p11c, G.
3. Capture: Machine selected, Rigidity open.

### P4 tool save
1. Registry row + args + dispatch + handler. Gate:
   `command_surface_completeness`, dc5a, wp27, G.
2. Panel: the catalog list, "New catalog…", the mark. Replace the two
   `state.panels` fields. Gate: up2 (raw `DragValue` allowance for
   `tool.rs` stays 1), ic1 Tool cap re-measure (18 today), G.
3. Capture: a tool selected; (a) draft equal; (b) draft edited; (c) list open.

### P5 setup panel and width
1. `properties/setup.rs`: delete the Delete control, `setup_count`, the
   expect; edit the caller. Rewrite the first test of
   `setup_deletion_routes_wp28.rs` (63-71) to assert that `setup.rs` holds
   no `RequestRemoveSetup` and no "Delete setup". Gate: wp28,
   rail_row_menus_stage2, G.
2. `app.rs`: the two consts, the one id `"inspector"`. Edit the tests that
   name the old ids or widths: panelfit (`WIDTHS` line 67; ids 122, 127,
   137), ic1 (delete `SETUP_PANEL_WIDTH`, line 62; draw the Setup-side
   panels at `INSPECTOR_DEFAULT_WIDTH`; re-measure Stock 16, Setup 18,
   Tool 18, Post 6, Machine, Model 2D 4, Model 3D 11), r2 (447), f22
   (106), up4 (389). Each test imports the const from `rs_cam_viz::app`
   (pattern: `the_sim_inspector_is_tabbed_ic3.rs:38`). Gate: those tests, G.
3. Capture: Setup and Toolpaths, same selection kind, 1400 × 700. The
   right panel edge has the same x in both.

## 4. Sentry and injections

New sentry `crates/rs_cam_viz/tests/the_setup_rail_rows_are_one_shape_s4.rs`
(egui harness, `setup_panel::draw`, read `automation` records):

- `a_row_with_a_tree_turns_its_mark`: Models and Tools rows record a
  disclosure; Stock and Machine do not.
- `each_add_line_names_its_action`: open Models → `rail.setup.models.import`
  with label "+ Import model"; open Tools → `rail.setup.tools.add` with
  "+ Add tool"; `rail.setup.add_setup` label is "+ Add setup". No record has
  label "+" alone.
- `no_rail_row_has_a_more_menu`: no id ends in `.more`.

Further asserts in the part tests:
- P2 `machine.list` sends `ImportMachineFromLibrary` for a library item;
  `machine_panel.rs` holds no `machine_library::load(` and no
  `machine_library::save(` (code only, anchor `machine.list`).
- P4 `tool.rs` holds no `add_or_replace_tool` (anchor `SaveToolToLibrary`);
  no "saved" text in any harness frame.
- P6 `scroll_bars_show_at_rest_s4`: dormant handle opacity > 0 and
  `floating_allocated_width` equals `ScrollStyle::floating()`.

Injections that must go red:
1. Put back the bare "+" label on `rail.setup.add_setup` →
   `each_add_line_names_its_action` red.
2. Draw the triangle on the Stock row → `a_row_with_a_tree_turns_its_mark` red.
3. Put back the direct `machine_library::load` in the panel → the P2 scan red.
4. Call `add_or_replace_tool` from `tool.rs` → the P4 scan red.
5. Delete the `style.spacing.scroll` line → `scroll_bars_show_at_rest_s4` red.
6. Set the Setup layout id back to `"setup_properties"` → panelfit red
   (the id list names `"inspector"` only).

## 5. Stop rules

- Out of scope: Stage 5 (inspector headings, w6 `FILES`), Stage 7
  (Simulation panel width), Stage 8 (project state), Stage 2 P5 step 3 (the
  compact tool text). Do not edit them.
- Do not change the Reach default (O1) or pick mode on select (O2).
- Stop and report if a row cap in ic1 grows past the right panel at 700 px
  height, or if a part needs a second new `UiCommand`.
- Stop and report if a test outside the lists in E4 turns red.
- Stop on any red gate. Do not edit code on red; report first.
- Do not change a left width (F29, Q6).

## Breaks (state each)

| Part | Break |
|---|---|
| P1 | ids gone: `rail.setup.tools.more`, the chevron of `rail.setup.stock` and `rail.setup.machine`. New: `rail.setup.models.import`, `rail.setup.tools.add`. `rail.setup.add_setup` label "+" → "+ Add setup". MCP text `mcp_server.rs:638`. |
| P2 | ids gone: `preset`, `import_from_library`. New: `machine.list`. State fields renamed. |
| P3 | `RigidityValue` gains fields (core API). Wire unchanged. |
| P4 | New `UiCommand::SaveToolToLibrary` (GUI only). Text "✓ saved" gone; "● modified" → "● Not applied". State fields renamed. |
| P5 | Panel ids `setup_properties`, `toolpath_properties` → `inspector`. Stored widths reset once. Setup inspector 280 → 340. |
| P6 | none |

No key changes.

## Open questions

- Q1 (lead): one inspector width 340 (R4 ruling) for Setup too. Recommend 340.
- Q2 (lead): labels "Adaptive stepover" (× Ø) and "Force limit" (N). The UI
  word list keeps "budget" for memory, so not "Force budget".
- Q3 (lead): rounding: 2 decimals for the factor, 1 for newtons (sources in 2.3).
- Q4 (lead): the draft word "Not applied" in place of "modified".
- Q5 (lead): add the Setup-side files to w6 `FILES`. Recommend after Stage 5.
- Q6 (OPERATOR): F29 left width. Recommend no change until Stage 2 P5 step 3 ships.
- Q7 (lead): drawer titles that state a value (M11). Recommend keep (p11c pins them).
- Q8 (lead): Simulation right width (F30) → Stage 7.
- Q9 (lead): M13 rest ("XY Method" cut, "All models (unconstrained)") → Stage 5.
- Q10 (lead): a "+" line shows only in an open tree. Recommend so; the empty
  row already opens the library or the file dialog.

## Evidence (for the lead)

### E1 State at HEAD per Stage 4 item

| Item | Exists [C] | Done | Left |
|---|---|---|---|
| 1 rail rows | `resource_row` match on `menu`: "…" menu or `CHEVRON` (`setup_panel.rs:512-610`); bare "+" (`93-104`) | Models tree is the selection (Stage 2) | one mark, labelled "+" lines |
| 2 machine | preset `DropDown` + "Import…" library `DropDown` + "Save as" row (`machine_panel.rs:23-138`); "Manage…" is an item (stage2_p3_report deviation) | kit rows (Stage 2 P3) | one list; doors; rigidity labels |
| 3 tool | "Save to library" text field + direct core write (`tool.rs:96-138`); "✓ saved" (`tool.rs:80`) | kit row | catalog list, command, mark |
| 4 setup | Delete in inspector (`properties/setup.rs:59-65`); row menu Delete exists; widths 280 vs 340 (`app.rs:595-606`, `734-744`) | row menu Delete (Stage 2 P4) | delete inspector copy; one width |
| 5 scroll | egui default floating, dormant 0.0; `DropDown` height cap | popup cap | visible bar at rest |

### E2 Findings closed

- M09: "✓ saved" vs "Modified" (IA_FINDINGS). P4.
- M11: library "Import" looks like a command; code names and long `f64` in
  Rigidity; list cut without a bar. P2, P3, P6.
- M13: "Remove Setup" first control; 60 points wider in Toolpaths. P5.
- M03: rail rows of different shape. P1.
- F22 (FINDINGS.md:401): bare "+". P1. F29 (525): part, see Q6. F30 (535):
  Setup/Toolpaths part in P5; Simulation part to Stage 7.

### E3 Alternatives rejected

- Keep two machine drop-downs: M11 shows the operator reads "Import" as a
  command. One list with headers is the industry form (Fusion machine
  library) [I].
- `DropDown::groups` for the machine list: it takes eager slices
  (`drop_down.rs:139`), so the library directory is read every frame [C].
- A new `UiCommand` for machine import: `AppEvent::ImportMachineFromLibrary`
  exists (`controller/events/mod.rs:435`) [C]. Reuse it.
- `SaveToolToLibraryArgs` with a `Box<ToolConfig>`: the handler would then
  save a draft that is not in the project. The `ToolId` form saves what the
  project holds [I].
- Rigidity rounding in the panel: the panel would own a format rule that
  core texts also own. Core `display()` keeps one owner.
- `ScrollStyle::thin()` whole: it allocates width and moves every panel
  layout (`style.rs:619-637`) [C].
- Width 280 for both: R4 ruling fixes 340 for the Toolpaths inspector
  (`app.rs:734-744`) [C].

### E4 Tests that name a touched file (grep over `crates/rs_cam_viz/tests`)

- `setup_panel.rs`: every_side_panel_fits_its_width_g_panelfit,
  the_toolpath_card_is_five_elements_dc1, rail_row_menus_stage2 (allowed
  menu_button locals `["", "", "", "more"]`, line 509),
  file_dialogs_run_off_the_frame_f218, setup_deletion_routes_wp28,
  the_setup_rail_is_one_weight_dc4, the_viewport_dock_reaches_every_option_g_vpdock
  (922-932), every_object_has_one_eye_e6 (224, 275).
- `machine_panel.rs`: the_machine_panel_names_the_rigidity_class_p11c,
  file_dialogs_run_off_the_frame_f218 (112-129), panel_drafts_leave_egui_memory_ui09,
  component_contracts_up2 (724 raw label 1, 891 raw DragValue 1),
  the_head_and_shoe_rows_fit_the_rail_h2 (222).
- `properties/tool.rs`: component_contracts_up2 (903), the_inspector_text_is_bounded_ic1 (509).
- `properties/setup.rs`: setup_deletion_routes_wp28.
- `ui/tokens.rs`: panels_read_the_token_module_up1, every_object_has_one_eye_e6.
- `drop_down.rs`: panel_drafts_leave_egui_memory_ui09, component_contracts_up2.
- panel ids: panelfit, pin_section_fixes_in_place_r2 (447),
  the_geometry_rows_fit_the_inspector_f22 (106),
  inspector_width_is_tab_independent_up4 (389).
- `ui_command.rs`: command_surface_completeness, the_feeds_modal_holds_one_scope_dc5a,
  viewport_draws_selected_only_wp27.
- MCP text: `src/mcp_server.rs:638` (`rg` skipped this file in one search;
  use `grep -r` to confirm a full list).

### E5 Numbers used and their source

| Number | Source [C] |
|---|---|
| 340, 420 | `app.rs:734-744` R4 comment; `app.rs:214` `SIDE_PANEL_MAX_WIDTH` |
| 280, 240 | `app.rs:595-606`, `727`, `806` |
| 0.25 | `machine/mod.rs:304` `impl Default for RigidityProfile` |
| `.1` N | `tool_load/depth.rs:446`, `:636`; `tool_load/verdict.rs:1431`; `from_tool_load.rs:848` |
| caps 16/18/18/6/19/4/11 | `the_inspector_text_is_bounded_ic1.rs:501-512` |
| dormant 0.0 / 1.0 | `egui-0.36.2/src/style.rs:643-653`, `626-627` |

## Rulings (lead, 2026-12-16)

- L1 (Q1): the inspector is 340 wide in Setup and in Toolpaths. One panel
  id `"inspector"`.
- L2 (Q2): the labels are "Adaptive stepover" and "Force budget". NOT
  "Force limit": core names this limit "machine force budget" on each
  surface (`LimitKind::ForceBudget`, `limits/mod.rs:183`; 176 uses against
  7 of "force limit"). One word for one meaning wins over the word list
  line; the word list line in `ui/CLAUDE.md` now names the exception.
- L3 (Q3): 2 decimals for the factor, 1 for newtons, with a proof: a core
  test prints `display()` for each machine preset and each rigidity class
  and asserts that the text parses back to the value within half of the
  last digit. If a preset value does not hold (for example 0.125), the
  implementer stops and reports; the lead then rules on the decimals.
- L4 (Q4): the draft mark reads "● Not applied".
- L5 (Q5): the Setup-side files join the w6 scan after Stage 5.
- L6 (Q6): Stage 4 changes no left width. Stage 2 P5 step 3 shipped
  (`9aa404797`). The Toolpaths rail row fits at 240 (`s6_p7_toolpaths.png`).
  The Simulation rail row still cuts its text (`s6_p7_simulation.png`);
  Stage 7 owns that row. No operator question is left here.
- L7 (Q7 to Q10): accepted as recommended.
- L8: the parts run as four agents, one at a time: A = P6 + P1, B = P2 +
  P3 (both own `machine_panel.rs`), C = P4, D = P5.
- L9 (2026-12-16, from the capture of a new project): an empty Models or
  Tools list shows its "+" line at once. An empty list has no tree to
  open, and the add is the first act of a new project. This reverses the
  empty-list part of L7 (Q10). Test `an_empty_list_shows_its_add_line`.
- L3 restated (2026-12-16; agent B found that the first form could fail
  only on an exact tie): the stepover factor is a STATED number, so its
  text must parse back to the stored value exactly; the force budget is a
  DERIVED number, so its text is a rounding at the 1 decimal of the core
  texts of this limit, and the test claims only that.
- L10 (2026-12-16, from the capture `s4_b_machine_list.png`): "Save as…"
  is an item of the Machine list, above "Manage…". As a row action it left
  two letters of the machine name ("Ge…"). This departs from FIX_PLAN
  Stage 4 item 2 ("beside it"): the inspector has no room beside the list.
- L11 (2026-12-16, the brief of agent C): the tool "Save to library" list
  is an action list. A catalog click saves at once (no second "Save"); the
  closed face reads "Choose a catalog…"; "New catalog…" opens ONE Name
  row. The list is disabled while the draft differs from the project tool.
  A library save never marks the project edited. The only draft field is
  `tool_new_catalog`.
