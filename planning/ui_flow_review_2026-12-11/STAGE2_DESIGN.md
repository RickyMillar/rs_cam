# Stage 2 design: shared components and one vocabulary

Date 2026-12-12. Scope: `FIX_PLAN.md` Stage 2 (M04, M07, M08, M12, F24,
F27, F28 in part, M09 labels). Paths are under `crates/rs_cam_viz/src/`
unless they start with a crate name. Tags: [C] code, [M] measured, [I]
inferred. The `rg` counts were taken on 2026-12-12 at HEAD `15d2670fc`.

## 1. Recommendation

1. Promote the inspector combo helpers into one kit `DropDown`. Every raw `egui::ComboBox` moves to it, and the material picker becomes a grouped `DropDown` with a filter.
2. `PropRow` is the one form row. Delete `ValueRow`, `OptionalValueRow` and `KeyValueRow`. No label ends in a colon.
3. One function, `choice::pick`, owns the choice rule: 2 or 3 values give a segmented `ChoiceRow`, and more values give a `DropDown`.
4. One `RowMenu` builder draws the "…" button and the right-click menu of every row. Delete is always last, after a separator.
5. The core owns the three labels (`ToolConfig::label`, `ProjectSession::setup_label`, `op_label`). "⚡" marks a suggested value only. Five parts do the work: P1 first, then P2 to P5 in parallel.

## 2. The decided design

### 2.1 `DropDown` — new `ui/components/drop_down.rs`

- `DropDown::new(id_salt: &str, selected: &str)` returns a builder.
  - `.items(&mut T, &[(T, &str)]) -> bool` handles a fixed list.
  - `.groups(&mut T, &[(&str, &[(T, &str)])]) -> bool` draws each group name as a non-selectable header in ONE flat list.
  - `.filter(id)` adds a filter field at the top of the popup.
  - `.show_ui(|ui| ..)` handles a dynamic list (tools, setups, models).
  - `.show_in(ui, row: PropRow)` draws the drop-down in the control column of the row.
- The builder draws through the Stage 0 door `automation::combo` (`ui/automation.rs:395`) [C]. The local id is the slug of the row label, or `.automation(local)` when given. No part loses a record (§3, the automation rule).
- Rules. The builder owns each rule, and no caller sets them:
  - The width is always the full control column. This is what `combo_control` does today (`properties/linking_dressup.rs:271`) [C].
  - The arrow is the one egui `ComboBox` arrow. No item text and no selected text holds "▼", "▾", "▶" or "▸".
  - The closed text is `.truncate()`. The hover gives the full selected text.
  - The popup height is the window height minus a `tokens` margin, and egui scrolls the popup.
- `combo_param` (:246), `combo_in_row` (:259) and `combo_control` (:271) in `properties/linking_dressup.rs` are deleted. Their 29 callers [M, §E1] call `DropDown` or `pick`.
- The material picker (`properties/stock.rs:325-410`) becomes `DropDown::groups(..).filter(..)`. The groups are Softwood, Hardwood and each non-wood category.
  - The literals `"Wood  ▶"` (:345), `"{}  ▶"` (:359, :395) and `"  ▼"` (:326, :327) are deleted. This fixes M12.
  - No submenu API exists.

### 2.2 The form row — `PropRow` (`ui/components/prop_row.rs`)

- `PropRow` keeps its API. It has the label column on the left (`LABEL_COL_WIDTH`), truncate plus hover, and the unit as a suffix inside the well (`.unit`, :236) [C].
- `ChoiceRow` reads `label_cell` from `prop_row.rs` (:70) [C], not from `value_row.rs`.
- `PropRow::new` gets `debug_assert!(!label.ends_with(':'))`. The harness tests run debug builds, so a colon label fails a test.
- The panels without `PropRow` today: `properties/{tool,stock,head,machine_panel,post,obstacles,stock_changes,setup}.rs`, `pin_wizard.rs`, `preferences.rs`, `pick_bar.rs` and `import_modal.rs` [M, §E1]. P3 moves them.
- Then P3 deletes `components/value_row.rs` (`ValueRow`, `OptionalValueRow`, the dead `ValueRow::suggest`) and `components/kv_row.rs` (`KeyValueRow`).

### 2.3 The choice rule — new `ui/components/choice.rs`

- `pub fn pick<T: PartialEq + Copy>(ui, row: PropRow, id_salt, value: &mut T, options: &[(T, &str)]) -> bool`.
  - `options.len() <= 3` draws `ChoiceRow` (segmented, `Button::selectable`, `choice_row.rs:108`) [C].
  - `options.len() >= 4` draws `DropDown::items`.
- `pick` is the one owner of the rule. A panel never selects the kind.
- A dynamic list (tools, setups, models) always uses `DropDown::show_ui`, because its length changes.
- A `selectable_label` that selects a ROW (for example `setup_panel.rs:316`) stays.
- The 51 `selectable_label` and 73 `selectable_value` hits [M] are NOT the work count. Most `selectable_value` calls are items inside a combo, and they go with their combo.
- §E3 lists the controls that change kind.

### 2.4 `RowMenu` — new `ui/components/row_menu.rs`

```rust
pub struct RowMenu<'a> { scope: String, sections: Vec<Vec<Item<'a>>>, rename: Option<AppEvent>,
                         duplicate: Option<AppEvent>, delete: Option<(&'static str, AppEvent)> }
impl<'a> RowMenu<'a> {
    pub fn new(scope: String) -> Self;                         // e.g. format!("toolpaths.op.{raw}")
    pub fn section(self, items: Vec<Item<'a>>) -> Self;        // extras; a separator between sections
    pub fn rename(self, door: Option<AppEvent>) -> Self;       // None: no item
    pub fn duplicate(self, door: Option<AppEvent>) -> Self;
    pub fn delete(self, label: &'static str, door: AppEvent) -> Self; // "Delete" or "Delete setup…"
    pub fn attach(self, ui: &mut Ui, row: &Response, events: &mut Vec<AppEvent>);
}
pub fn take_name_focus(ui: &Ui, field: &Response, flag: &mut bool); // focuses once, clears the flag
```

- `attach` draws the "…" button (`ELLIPSIS`) at the right end of the row. It calls `automation::menu_button(ui, "menu", WidgetKind::RowMenu, ..)` (`automation.rs:370`) inside an `automation::Scope` of `scope` [C]. It also calls `row.context_menu`. Both call ONE private `fill`, so the two menus are always equal.
- `fill` draws the order by construction:
  - the extras sections first;
  - then Rename and Duplicate;
  - then a separator and Delete, in `tokens::DANGER`.
  No caller can put Delete elsewhere.
- **Rename.** Rename uses the name field that each editor already has. It selects the row and focuses that field. No new core door is needed.
  - The door is `AppEvent::RenameRow(Selection)`, which is new in `ui/mod.rs`. The handler (`controller/events/mod.rs`) selects the row and sets `state.panels.focus_name = true` (a new field in `state/panels.rs`).
  - Each name field calls `take_name_focus`. The fields are `properties/setup.rs:45`, `properties/tool.rs:156`, `properties/toolpath_panel.rs:109`, `properties/obstacles.rs:294` and `properties/stock_changes.rs:426` [C].
  - A model has no name field, so the model row has no Rename (R-B).
- **One setup menu.** `setup_panel::setup_row_menu(setup_id, ctx) -> RowMenu` is the one builder. Two surfaces call it: the Setup-rail card (`setup_panel.rs:496`) and the Toolpaths setup header (`toolpath_panel.rs:1198`). This closes M08 on both surfaces.
- §E4 gives the target menu of each row.

### 2.5 The labels — core owners

| Label | Owner (one function) | Text |
|---|---|---|
| Tool | `ToolConfig::label(&self) -> String`, `rs_cam_core/src/compute/tool_config.rs` | `"T{tool_number} {name} · {summary()}"`. The name part drops when it is empty or equals the `new_default` type name (:757). |
| Setup | `ProjectSession::setup_label(&self, SetupId) -> String`, `rs_cam_core/src/session/mod.rs` beside `find_setup_by_id` (:2636) | The name, or `"Setup {position+1}"`. This is the body of viz `controller.rs:445`, moved. |
| Operation | `ProjectSession::op_label(&self, ToolpathId) -> String` and free `op_label_at(number: usize, name: &str)` | `"#{n} {name}"`, n = 1-based position in `toolpath_configs()`. This is the rule of `overlays/live.rs:135` `toolpath_number`. |

- The `T{tool_number}` prefix separates two equal tools (M07). `tool_number` is the M6 number (`tool_config.rs:592`). `new_default` sets it to `id + 1` (:766), and `session/pins.rs:650` sets it to max + 1 [C]. Core does not prove that the number is unique [I]. A repeated "T3" on screen then shows a real fault in the output.
- `summary()` STAYS, unchanged. It feeds the sim-prefix cache key (`rs_cam_core/src/compute/sim_prefix.rs:799`), the trace and the CLI (`rs_cam_cli/src/job.rs:1477`) [C]. Nothing in the hash changes.
- `ToolConfig::short_label` (:1175) is DELETED. Its callers (`properties/tab_badges.rs:321`, `toolpath_panel.rs:564`) [C] use `label()`. This removes the "End mill" against "End Mill" split.
- The Simulation row (`sim_op_list.rs:429`) shows `label()` of the session tool of `boundary.id`. It does not show `boundary.tool_name`.
- The core headlines change from `TP{id} '{name}'` to `op_label`:
  - the 8 sites in `session/compute/diagnostics.rs`;
  - the 2 sites in `hole_sources.rs` (`HoleOp` gets `label: String`, filled at `diagnostics.rs:2287`);
  - `sim_triage.rs:1959`, which reads a label map that `diagnostics.rs:580` builds with `op_label`.
- **A stated break.** These headlines reach MCP with a 1-based "#n". The MCP parameter `toolpath_index` stays 0-based (`rs_cam_mcp/src/server.rs:680`) [C]. A verdict also carries `offender_toolpath_ids`, so an agent keys on the id, not on the text. The MCP fallbacks `app/mcp/commands.rs:1701,1781` stay.

### 2.6 "⚡"

- The ONE meaning is a passive mark, "the suggested value": `feeds_speeds.rs:17` `SUGGESTED_GLYPH`, painted at :984 [C].
- No button face and no sentence holds "⚡". §E5 lists each site.
- `components/suggest.rs` (`SuggestButton`, the "⚡⚡" `SuggestScope::Recipe`) is deleted after Stage 1 item 2 gives the Passes buttons text.

### 2.7 The words

The word list goes into `ui/CLAUDE.md` (FIX_PLAN Stage 2 item 7). §E6 gives the sites. Each change goes to the part that owns the file. Stage 9 adds the word sentry; Stage 2 adds no word scan.

- **Remove and Delete.** "Delete" destroys a row object. "Remove" takes an item out of a set or off a part. Only the §E6 sites change.
- **The machine preset.** The label is "Machine preset", with no colon. When the fields match no preset, the closed text is `"{machine name} (edited)"`, not "Custom" (`machine_panel.rs:131,134`).
- **Setup.** The drawer "Setup & run" (`sim_op_list.rs:97`) becomes "Run order". "Setup" then names the workspace and the setup object only.

### 2.8 `ui/CLAUDE.md` (P1)

A script built the new file in the scratchpad: 3912 characters (3916 bytes), under 4,000 [M]. Make four line edits and add one section:

- Line 11: `- \`sim_*.rs\`: the Simulation workspace (\`sim_cut_chart.rs\` the cut heat map; \`sim_op_list.rs\` "Run order"). The inspector is the verdict line, then ONE \`TabStrip\`.`
- Line 21: `- Every sim limit row is a core \`CheckRow\` from \`cached_limit_rows\`; no viz match on a limit or state enum (\`no_surface_matches_a_limit_p29_10\`).`
- Line 23: `- Feed modulation is ONE stored switch: the \`ChoiceRow\` \`feed_modulation_control\` sends \`AppEvent::SetFeedModulation\`.`
- Line 27: `- A panel draws a field, list, table, menu or message with the kit (\`components/\`): a field is \`PropRow\`, a value pick \`choice::pick\` (2-3 values segmented, more a \`DropDown\`), a row menu \`RowMenu\`. Names come from core \`ToolConfig::label\`, \`setup_label\`, \`op_label\`. "⚡" marks a suggested value; never a button face.`
- Before `## Sentries`, add:

```
## Words (one word, one meaning)

project (not Job); Simulation (not Verification); Alignment pins (not Dowels, Pin setup); Retract height, Feed height = planes, Feed rate = speed; Delete = destroy a row, Remove = out of a set; limit, over limit (not ceiling, exceeding); budget = memory only; Stock corner (not Origin), work zero = the datum; out of date (an edit), not complete (no result); Run order (not Setup & run).
```

The cut facts (`draw_trace_badge`, `role_of_tone`, `CheckRow::worse_than`, `DebugSpanKind::help`, `FeedModulationSwitch::label`, `properties::draw_emitted_feeds_line`) move into `planning/folder_notes/rs_cam_viz__ui.md`. In `components/CLAUDE.md`, add `drop_down.rs`, `row_menu.rs` and `choice.rs`, and delete the `kv_row.rs`/`value_row.rs` COMPAT line.

## 3. Edit list (in order, a gate after each step)

The gate of each step has three parts:

1. Run the named sentries.
2. Run `cargo test -p rs_cam_viz -q --lib`.
3. Run clippy for the crate.

Run cargo through `scripts/cargo_lane.sh`, in `timeout`. A core edit also runs `cargo test -p rs_cam_core -q --lib` and `-p rs_cam_mcp`.

1. **P1 kit** (runs in parallel with step 2).
   - Add `drop_down.rs`, `choice.rs` and `row_menu.rs`. Point `ChoiceRow` at `prop_row::label_cell`. Add the colon `debug_assert!`.
   - Add four harness tests to `tests/component_contracts_up2.rs`:
     - `a_drop_down_fills_the_control_column_s2`.
     - `a_drop_down_text_has_no_arrow_glyph_s2`.
     - `the_choice_rule_switches_at_four_s2`: 3 options paint buttons, and 4 options paint one box.
     - `delete_is_last_after_a_separator_s2`.
   - Write the text of §2.8.
   - Gate: `--test component_contracts_up2`.
2. **P5 step 1.** Add `ToolConfig::label`, `ProjectSession::setup_label`, `op_label` and `op_label_at`, with core unit tests (`op_label_counts_from_one`, `two_equal_tools_have_two_labels`). Delete nothing. Gate: core `--lib`.
3. **P2, P3, P4 and P5 step 2 run in parallel** after steps 1 and 2 are merged. P2 also waits for the merge of Stage 1 item 2, because `linking_dressup.rs:170` and the Strategy chip (`surface_3d.rs:207`) belong to Stage 1. Each part has its own gate:
   - P2: `the_inspector_draws_only_kit_rows_w6`, `operations_registry_ui05`, `the_geometry_rows_fit_the_inspector_f22`, `--lib` `properties::tests`.
   - P3: `stock_panel_edit_clears_auto_from_model_r12`, `the_head_and_shoe_rows_fit_the_rail_h2`, `pin_editor_and_viewport_p7`. The compile after the compat deletion is part of the gate.
   - P4: the new `tests/rail_row_menus_stage2.rs` (for each row kind, the "…" menu items equal the right-click items, and Rename focuses the name field), then `viewport_draws_selected_only_wp27`.
   - P5: core `--lib`, viz `--lib` (the `g_rapidframe` controller test), `rs_cam_cli` tests and `ui_string_hygiene`. P5 deletes `suggest.rs` only after Stage 1 is merged.
4. **P5 step 3** (after P2 and P4 are merged). Delete `ToolConfig::short_label`. The compile is the gate. Run the full lint.
5. **The lead.** Take Stage 0 atlas screenshots, before and after, for the tool, stock, machine, setup, toolpath and simulation panels. Check four things:
   - no colon in a label;
   - no doubled arrow;
   - one tool label everywhere;
   - the "…" menu equals the right-click menu.

### Parts (owned files: a scratch list of 69 file lines; `sort | uniq -d` gives 0 lines)

| Part | Owns | Size | Proof |
|---|---|---|---|
| P1 kit | `components/{drop_down,row_menu,choice,choice_row,mod,prop_row,sparkline}.rs`, `components/CLAUDE.md`, `ui/CLAUDE.md`, `planning/folder_notes/rs_cam_viz__ui.md`, `tests/component_contracts_up2.rs` | small | 4 harness tests |
| P2 inspector | `properties/linking_dressup.rs`, `properties/operations/*`, `properties/toolpath_panel.rs`, `properties/toolpath_panel/tabs/*`, `properties/{feeds_speeds,tab_badges,mod,model_sim_panels,tests}.rs`, `tests/the_inspector_draws_only_kit_rows_w6.rs` | medium | W6 scan extended (§4) |
| P3 Setup-side panels | `properties/{tool,stock,setup,head,machine_panel,post,obstacles,stock_changes}.rs`, `{pin_wizard,preferences,pick_bar,import_modal,tool_library_modal,multitool_planner}.rs`, `components/{value_row,kv_row}.rs` (delete) | medium-large | compile after the deletion; W6 `FILES` widened |
| P4 rails | `{setup_panel,toolpath_panel,sim_op_list,setup_deletion_modal}.rs`, `ui/mod.rs`, `state/panels.rs`, `controller/events/mod.rs`, `tests/rail_row_menus_stage2.rs` | medium | the rail harness test |
| P5 labels, words, ⚡ | core `compute/tool_config.rs`, `session/mod.rs`, `session/compute/{diagnostics,tests}.rs`, `compute/alignment_pins/hole_sources.rs`, `stock/sim_triage.rs`; `rs_cam_cli/src/job.rs`; viz `controller.rs`, `controller/tests/rapid_collision_verdict_g_rapidframe.rs`, `overlays/{live,panel,legend_rail}.rs`, `{viewport_overlay,sim_trace_modal,sim_diagnostics,readiness_panel,sim_timeline,menu_bar,shortcuts_window,status_bar}.rs`, `feeds/{compare,why}.rs`, `components/suggest.rs`, `app/{input,export}.rs` | medium | core tests; changed assertion strings |

- Each part moves the label calls, the words and the "⚡" texts in the files it owns.
- `export_wizard.rs` is not in Stage 2. Stage 8 rewrites it (R4), and Stage 8 must use `DropDown` and `pick`.
- `components/glyph_tests.rs:208` checks that the font holds U+26A1. The glyph stays (`SUGGESTED_GLYPH`), so the test does not change.

**The automation rule.** A site that records today keeps its id. The id moves into the component (`automation::combo` in `DropDown`, `automation::menu_button` in `RowMenu`). Before the merge, run `rg -c 'automation::' src`. The total must be the same or higher, and no `get_ui_widgets` id that the Stage 0 atlas uses may go away. The current users are `menu_bar.rs` 10, `viewport_overlay.rs` 3, `tab_strip.rs` 3, `data_table.rs` 3, `workspace_bar.rs` 2, `status_bar.rs` 2, `linking_dressup.rs` 2, `section.rs` 2, `choice_row.rs` 2, `load_refusal_modal.rs` 1, `prop_row.rs` 1 and `app.rs` 1 [M].

## 4. The sentry and the injections

- **The compiler.** After the deletions, a new caller of `ValueRow`, `OptionalValueRow`, `KeyValueRow`, `short_label`, `combo_in_row`, `combo_control`, `combo_param` or `SuggestButton` does not compile.
- **The extended sentry: `tests/the_inspector_draws_only_kit_rows_w6.rs`.** P2 extends it. P3 and P4 add their files (one line each in `FILES`). No parallel sentry is added.
  - Claim 1: add `"ComboBox::"`, `".context_menu("` and `"menu_button("` to `RAW`.
  - Claim 1: P3 adds the Setup-side files to `FILES`. The module doc already says that these files take the same doors "in a later pass".
  - Claim 3 (new): a second root `src/ui` holds `setup_panel.rs`, `toolpath_panel.rs` and `sim_op_list.rs`, scanned with the same `RAW`.
  - The `RAW_ALLOWED` entries come from the sites read at HEAD [C]:
    - `toolpath_panel.rs`, `menu_button(`, 1: the "+" add menu (:1230). It expires at Stage 3 (picker R2).
    - `setup_panel.rs`, `menu_button(`, 4: the tools header "…" (:382 in `resource_row`), "Add tool" (:253), "From library" (:265) and each library entry (:267). It expires at Stage 4 (the tool library list).
  - The other sites go to `RowMenu`: `toolpath_panel.rs:636` and `:664` (the op row), `toolpath_panel.rs:1198` (the setup header), `setup_panel.rs:172`, `:320` and `:496`, and `sim_op_list.rs:466`.
  - `export_wizard.rs` (Stage 8), `menu_bar.rs` (Stage 3) and `pick_bar.rs` (the viewport menu, not a row) are not in the scanned files.
  - Keep the non-vacuity anchors (the `fn` names in `FILES`).
- **Injections that must go red.** The implementer runs each one and reverts it:
  1. Add `egui::ComboBox::from_id_salt("x").show_ui(ui, |_| {});` to `properties/operations/drill.rs`. W6 claim 1 fails.
  2. Add `row.context_menu(|ui| { ui.button("Delete"); });` to `sim_op_list.rs`. W6 claim 3 fails.
  3. In `row_menu.rs` `fill`, draw Delete before Rename. `delete_is_last_after_a_separator_s2` fails.
  4. In `choice.rs`, change `<= 3` to `<= 4`. `the_choice_rule_switches_at_four_s2` fails.
  5. Add `" ▾"` to the `DropDown` selected text. `a_drop_down_text_has_no_arrow_glyph_s2` fails.
  6. Make `op_label_at` use the 0-based position. `op_label_counts_from_one` fails.
  7. Drop `T{tool_number}` from `label()`. `two_equal_tools_have_two_labels` fails.

## 5. Stop rules

- Stop when a part needs a file that another part owns. Report the file to the lead and do not edit it.
- Stop P2 while Stage 1 item 2 is not merged.
- Stop when a change alters the text of `ToolConfig::summary()`.
- Stop when an allow-list must grow, other than the two expiring entries in §4.
- Stop when a component cannot carry an `automation` id that a raw site records today.
- Stop when `ui/CLAUDE.md` goes over 4,000 characters.
- Do not add core Rename or Duplicate commands. R-B decides them.
- Do not change a material name or a material row. R-D decides that.

## Rulings needed

- **R-A, the Simulation operation row menu.** Recommendation: "Jump to start" (`SimJumpToOpStart`), "Show in Toolpaths" (select the toolpath), then the cutting-move and rapid-move items. Do not add Rename, Duplicate or Delete, because a result list must not destroy a toolpath.
- **R-B, the missing doors.** Duplicate exists for a tool and a toolpath only (`AppEvent::DuplicateTool`, `DuplicateToolpath`) [C]. A model has no name field. Recommendation: a later core task adds Duplicate for a setup, an obstacle and a stock change, and a model name. Until then `RowMenu` omits an item that has no door.
- **R-C, "Origin" in the Stock panel.** Recommendation: "Stock corner". "Work zero" stays the datum (F27).
- **R-D, "White Oak" and "Oak, white".** The two entries come from two core sources: `WoodSpecies::WhiteOak` (`rs_cam_core/src/material/mod.rs:168`) and the FPL row `FPL_ROW_OAK_WHITE` (:31) [C]. A merge changes material data and can move the power fixtures. Recommendation: a separate core task, outside Stage 2.

## Evidence (for the lead)

### E1. Inventory (rg over `crates/rs_cam_viz/src/ui`, 2026-12-12) [M]

| Widget kind | Shared component | Raw sites | Files (count) |
|---|---|---|---|
| `ComboBox::` | `DropDown` (new) | 31 | export_wizard 5, toolpath_panel/tabs/geometry 4, tool 3, setup 3, machine_panel 3, operations/mod 2, linking_dressup 2, multitool_planner 2, tool_library_modal 1, tab_badges 1, stock_changes 1, post 1, model_sim_panels 1, import_modal 1 |
| combo helpers | `DropDown` / `pick` | 29 | `combo_in_row` 21, `combo_param` 5, `combo_control` 3 |
| `menu_button(` | `RowMenu` / menu bar | 21 | menu_bar 9 (Stage 3), setup_panel 4, stock 4, toolpath_panel 3, sim_op_list 1 |
| `context_menu(` | `RowMenu` | 7 | setup_panel 3, toolpath_panel 1, stock_changes 1, obstacles 1, pick_bar 1 |
| `selectable_label(` | `pick` / list row | 51 | setup 9, surface_3d 5, geometry 4, machine_panel 4, readiness_panel 3, 16 files with 1 or 2 |
| `selectable_value(` | combo items / `pick` | 73 | boundary_2d 15, surface_3d 12, export_wizard 8, project 7, tool 6, finishing 5, drill 4, linking_dressup 4, engrave 3, multitool_planner 3, 6 files with 1 |
| form row | `PropRow` | 30 callers | geometry 7, linking_dressup 6, feeds_speeds 6, tab_badges 3, geometry_tab 3, shoe_row 2, operations/mod 2, toolpath_panel 1 |
| compat row | to delete | 66 | `ValueRow::new` 55 (tool 13, pin_wizard 7, stock 6, head 6, preferences 6, obstacles 5, stock_changes 3, machine_panel 3, post 2, pick_bar 2, import_modal 2), `KeyValueRow` 8 (preferences), `OptionalValueRow` 3 |
| choice | `ChoiceRow` | 19 callers | preferences 5, stock_changes 3, head 2, 9 files with 1 |
| `CollapsingHeader::` | `Details` / `disclosure` | 13 | not in Stage 2 |

### E2. Why `DropDown` extends `combo_control`

`combo_control` (`linking_dressup.rs:271`) already does the width, `.truncate()` and `selected_text` [C]. It is `pub(super)`, so no file outside `properties/` uses it. The three styles of M04 come from the raw sites that bypass it. A new parallel widget would make a fourth style. The Stage 0 door `automation::combo` already wraps the egui box, so `DropDown` adds no new record path.

### E3. Controls that change kind [I: the option count comes from the `selectable_value` count or the option array in a 40-line window after each call; `pick` decides at run time]

| Becomes segmented (2 or 3 values) | Stays a `DropDown` |
|---|---|
| `feeds_speeds.rs:1294` Spindle policy (2) | `boundary_2d.rs:645` Cleanup (4) |
| `linking_dressup.rs:748` and `surface_3d.rs:114` Entry style (3) | `drill.rs:57` Cycle (4) |
| `boundary_2d.rs:30` Direction, `:93` Pattern, `:272` Ordering, `:345` Side, `:438` Compensation (2 each) | `project.rs:92` Projection (5) |
| `boundary_2d.rs:183` Open paths, `:208` open side (2) | `project.rs:37` Surface (models, dynamic) |
| `engrave.rs:34` Compensation (3), `:93` Chamfer side (2) | `surface_3d.rs:559` and `tabs/passes.rs:280` Reference (tools, dynamic) |
| `finishing.rs:45` Direction (3), `:117` Direction (2) | `surface_3d.rs:427` Detector (count not read) |
| `project.rs:66` Direction (3), `:116` Side (3) | the raw `ComboBox` lists of tools, setups, presets |
| `surface_3d.rs:215` Strategy (2, after Stage 1), `:322` Ordering (2), `:649` Direction (2), `:773` Rest reference (3) | |
| `properties/tool.rs` Material Carbide/HSS (2); "Cuts at centre" Yes/No/? (3) | |
| Preferences "Present mode" (M20, a vertical button list) | |

Export "Output layout" (radio buttons, `export_wizard.rs`) belongs to Stage 8.

### E4. Target row menus [C; the "before" column is the IA_FINDINGS M08 table and the code]

| Row | Today | Target (extras │ base │ separator, Delete) |
|---|---|---|
| Setup (rail card and Toolpaths header) | the card has right-click "Remove Setup…" only (`setup_panel.rs:496`); the header "…" has "Regenerate setup only" (`toolpath_panel.rs:1198`) | Generate setup │ Rename │ ─ Delete setup… |
| Model | right-click Reload from disk, Delete (`setup_panel.rs:172`) | Reload from disk │ ─ Delete |
| Tool | right-click Duplicate, Delete (`setup_panel.rs:320`) | Rename · Duplicate │ ─ Delete |
| Operation | "…" equals right-click (`toolpath_panel.rs:636,664` → `card_menu`:938) | Generate · Inspect in Simulation │ Hide/Show · Cutting moves · Rapid moves │ Enable/Disable · Move up · Move down · Move to setup ▸ (with more than one setup; core `Command::MoveToolpathToSetup`, `session/command.rs:296`, gets a new `AppEvent`) │ Rename · Duplicate │ ─ Delete |
| Obstacle | right-click Edit, Delete (`obstacles.rs:243`), plus an inline "Remove" button (:256) | Edit │ Rename │ ─ Delete. The inline button is deleted. |
| Stock change | right-click Edit, Move Up, Move Down, … (`stock_changes.rs:335`) | Edit │ Move up · Move down │ Rename │ ─ Delete |
| Sim operation | "…" with the move items only (`sim_op_list.rs:466`) | R-A |

### E5. "⚡" sites outside the Passes-tab buttons [C]

| Site | Today | Becomes |
|---|---|---|
| `feeds_speeds.rs:17,984` | the passive mark | kept (the one meaning) |
| `feeds/compare.rs:42` / `:48` | "⚡ Apply all — changes the cut" / "⚡ Speeds only — holds the cut" | the text without the glyph |
| `feeds/compare.rs:515,517`, `:1387`, `feeds/why.rs:497` | "If you apply ⚡", a hover, a note | "If you apply the suggestion", and the same in each |
| `readiness_panel.rs:567` / `:578` | "⚡ Apply selected…" / "⚡⚡ Apply all toolpaths…" | the text without the glyph |
| `sim_timeline.rs:29` | "⚡ Mesh quality reduced…" | the text without the glyph (another meaning) |
| `components/suggest.rs:93,98` | `SuggestButton` "⚡", "⚡⚡ {label}" | deleted after Stage 1 |
| `value_row.rs:202` | `ValueRow::suggest`, no external caller | deleted with `value_row.rs` |
| `properties/tests.rs:1753` | asserts the Strategy chip "⚡" | Stage 1 changes it |

### E6. Words [M: counts over `ui/` code strings]

| Chosen | Goes | Sites (owner part) |
|---|---|---|
| project | Job | `menu_bar.rs:82,89` ("Open Job...", "Save Job"), `shortcuts_window.rs:17-18`, `status_bar.rs:233`, `app/input.rs:276,804`, `app/export.rs:544,591` (P5) |
| Simulation | Verification | `sim_op_list.rs:43` (P4) |
| Run order | Setup & run | `sim_op_list.rs:97` (P4). The `sim_diagnostics.rs:2787` test asserts that a text does not hold it; that test stays. |
| Retract height, Feed height | Retract, Feed (planes) | `operations/mod.rs:554-576`, `height_diagram.rs:488-512` (P2). "Feed rate" stays for the speed. |
| Alignment pins | Dowels, Pin setup | `pin_wizard.rs:65,220,418` (P3) |
| Delete (a row object) | Remove | `setup_panel.rs:499`, `setup_deletion_modal.rs:14,17,26` (P4); `properties/setup.rs:52,54`, `obstacles.rs:75,256,384` (P3) |
| Remove (kept) | — | `StockChangeOp::Remove` (a domain value), `selection_section.rs` (out of a set), `head.rs:260,420` (off the head), `tool_library_modal.rs:214`, `model_sim_panels.rs:497,525`, `list_box.rs` |
| Machine preset, "{name} (edited)" | "Preset:", "Custom" | `machine_panel.rs:131,134` (P3); `head.rs:160` loses the colon (P3) |
| limit, over limit | ceiling, exceeding | ceiling: `sparkline.rs` 2 (P1), `why.rs` 2 (P5), `feeds_speeds.rs` 1 (P2), `sim_diagnostics.rs` 1 (P5) |
| budget (memory only) | budget for a load | `why.rs` 1 (P5); `sim_cut_chart.rs` 4 goes to Stage 7 |
| out of date, not complete | Stale for both | Stage 7 (F13) |
| Stock corner | Origin (stock) | `properties/stock.rs` 1 (P3), after R-C |
| no colon | "Type:", "Material:" | every P3 file |

Not in Stage 2: the GUI and MCP op-kind names (`drop_cutter`) and the internal words of F28 go to Stage 9. "✓ saved" against "Modified" (`status_bar.rs:176`) and the "?" button with no label go to Stage 4, which closes M09 (FIX_PLAN line 113).

### E7. Label call sites [C]

- Tool callers that move to `label()`: `setup_panel.rs:316` and `:275` "{name} — {size_label}" (P4), `properties/tool.rs:41` (P3), `properties/mod.rs:684` (P2), `tab_badges.rs:321` (P2), `toolpath_panel.rs:564` (P4), `sim_op_list.rs:429` (P4).
- `summary()` callers that stay (a hash or a machine text): `rs_cam_core/src/compute/simulate.rs:3090`, `session/compute.rs:373`, `rs_cam_cli/src/job.rs:1477`, `controller/tests/stock_frame.rs:83`.
- Setup: `controller.rs:445` (P5), `multitool_planner.rs:97` "setup #{}" with a 0-based index (P3, M21), `legend_rail.rs:843` and `viewport_overlay.rs:191` (P5). The core default name (`session/command.rs:3014`) already gives "Setup N".
- Operation: `overlays/live.rs:135,146` (calls `op_label_at`), 9 uses in `overlays/panel.rs`, 5 in `legend_rail.rs`, `viewport_overlay.rs:185`, and "TP {raw+1}" in `sim_trace_modal.rs:96` and `sim_diagnostics.rs:468` (P5). The core sites are in §2.5.
- The assertions that change are `session/compute/tests.rs:1360-1361` and `controller/tests/rapid_collision_verdict_g_rapidframe.rs:281` [C]. The other "TP0" strings in tests are `expect` messages. The `app/input.rs:385` hit is a comment.
- Not changed: `rest_stock.rs` "#{raw}" (an id in a log) and the CLI job text "Op {i}" (`job.rs:1474`, a job-file op, not a session toolpath).

### E8. Alternatives rejected

- **A `DropDown::submenu` API for the material list.** Nested menus inside a `ComboBox` popup work badly in egui. The grouped flat list with a filter covers the about 65 hardwood species named in the comment at `stock.rs:382`.
- **Changing `summary()` into the label.** This changes the sim-prefix key and the CLI text, and the operator gets nothing from it.
- **An inline rename field inside the menu.** The tool and toolpath names have no single-field write door. Each editor already owns a name field, so the menu focuses that field.
- **A new word sentry now.** Stage 9 owns it, after Stages 2 to 8 settle the texts.
