# GUI fix plan Stage 5 P6: design (the last seven inspector files join w6)

Date 2026-12-16. HEAD `448b3700d`. Parent design: `STAGE5_DESIGN.md` §2.5, the P6
block at line 177, sentries §4, stop rules §5. This file does not restate them.
Marks: [C] read in the code (file:line), [I] inferred.

## 1. Recommendation (five lines)

1. Add two kit parts: `ItemRow` (a list row with a lead, a name, an optional summary line and a free menu square) and `ButtonRow` (a wrapped row of kit buttons with an optional lead text).
2. `ItemRow` replaces the private rail `list_row` in `ui/setup_panel.rs:430` [C]. One renderer draws every rail row, setup list row, checklist row and simulation boundary row.
3. Add two `NumberSpec` dials, `max_decimals` and `length_units`. The last two raw `DragValue` sites (machine junction, tool diameter) then go through `PropRow::number`.
4. The GRBL `$$` preview becomes one `DataTable`. Each recognised setting is one `DataRow`, and each hover stays.
5. Three parts, one implementer each, in order: P6a (kit and the setup lists), P6b (machine and head), P6c (tool and simulation). `RAW_ALLOWED` stays empty.

## 2. The decided design

### 2.1 `ItemRow` (new file `crates/rs_cam_viz/src/ui/components/item_row.rs`)

```rust
pub enum Lead<'a> {
    None,
    /// A checkbox with no text. It records `WidgetKind::Field` at `<id>.enabled`.
    Toggle { on: bool, hover: &'a str },
    /// A filled dot in `color` (a palette mark). It records nothing.
    Dot(egui::Color32),
    /// A caller widget (the rail model eye). It keeps its own clicks.
    Custom(Box<dyn FnOnce(&mut egui::Ui) + 'a>),
}

pub struct ItemRow<'a> { /* id, name, lead, selected, name_hover, trailing,
                            summary, menu_room, click_toggles */ }

impl<'a> ItemRow<'a> {
    pub fn new(id: &'a str, name: &'a str) -> Self;          // menu_room = true
    pub fn lead(self, lead: Lead<'a>) -> Self;
    pub fn selected(self, selected: bool) -> Self;
    pub fn name_hover(self, hover: &'a str) -> Self;          // hover of the row
    pub fn trailing_text(self, text: &'a str, hover: &'a str) -> Self;
    pub fn trailing_ui(self, width: f32, f: impl FnOnce(&mut egui::Ui) + 'a) -> Self;
    pub fn summary(self, text: &'a str) -> Self;              // 2nd line, muted caption
    pub fn menu_room(self, keep: bool) -> Self;               // false: no RowMenu
    pub fn click_toggles(self) -> Self;                       // checklist rows
    pub fn show(self, ui: &mut egui::Ui) -> ItemRowResponse;
}

pub struct ItemRowResponse {
    pub row: egui::Response,     // attach RowMenu::new(id) to this
    pub toggled: Option<bool>,   // the new toggle state, when it changed
    pub clicked: bool,           // a click on the row, not on the lead
}
```

Rules (the one owner of each rule is `item_row.rs`):

- Surface: the fill, the hover lift, `RADIUS_SM` and the `ROW_DENSE` height of `setup_panel.rs:441-470` [C]. Selected: `ACCENT_QUIET`.
- Width: lead, then the name. The name truncates in `available − trailing − menu square`. The menu square is `ROW_DENSE` wide when `menu_room` is true [C: `setup_panel.rs:459`]. The trailing text keeps its galley width. `trailing_ui` keeps the width the caller gives. At 240 and at 340 the name truncates first. The row never grows past `available_width`.
- Summary: one caption line in `TEXT_MUTED`, under the name, at the name start. It is inside the click area. It truncates. The full text is on hover.
- Automation: `record_as(ui, id, WidgetKind::Row, &row, name, None)`. The toggle records `WidgetKind::Field` at `<id>.enabled` with the label `name`. The caller builds `id` from the ENTITY id, never from a list index (L17).
- `click_toggles`: a click on the row flips the toggle and sets `toggled`. `clicked` stays false.
- Hover: the toggle shows its `hover`. The row shows `name_hover`. The trailing text shows its own hover.
- `RowMenu`: the caller calls `RowMenu::new(id.to_owned())…attach(ui, &resp.row, events)` [C: `row_menu.rs`]. The scope string equals the row id, so `<id>.more` and `<id>.context` sit under the row.
- The kit rule `components/CLAUDE.md` gets one line for `ItemRow` (the file is at 3991 of 4000 characters [C: `wc -c`]; replace a line, do not add net text).

### 2.2 `ButtonRow` (in `crates/rs_cam_viz/src/ui/components/button.rs`)

```rust
pub struct ButtonRow<'a> { lead: Option<(&'a str, egui::Color32)>, buttons: Vec<(Button, &'a str)> }
impl<'a> ButtonRow<'a> {
    pub fn new() -> Self;
    pub fn lead(self, text: &'a str, color: egui::Color32) -> Self; // short status word
    pub fn button(self, button: Button, hover: &'a str) -> Self;     // hover while enabled
    pub fn show(self, ui: &mut egui::Ui) -> Option<usize>;          // index of the click
}
```

- Layout: `ui.horizontal_wrapped`, lead first, the buttons in the given order, `SPACE_2` between. A narrow panel wraps the buttons to the next line. Nothing clips.
- A disabled button shows `Button::disabled_reason` on hover [C: `button.rs`]. `ButtonRow` adds no other rule.
- Automation: none, as `Button` (L16 extends to the row) [I].

### 2.3 `NumberSpec` dials (`crates/rs_cam_viz/src/ui/components/number.rs`)

- `pub fn max_decimals(self, n: usize) -> Self`. `fn drag` (number.rs:90) adds `.max_decimals(n)`. It excludes `decimals` (a debug assert).
- `pub fn length_units(self, units: SizeUnits) -> Self`. `fn drag` adds the parser and, for imperial, the formatter. One private fn `length_entry(drag, units)` holds the rule. `value_row.rs:168-176` [C] calls that fn; its own copy goes.

### 2.4 Each raw site and its replacement

V = the operator sees a change. Tone stays unless the row says so.

| Site [C] | Now | Kit call | Text, tone, warning | V |
|---|---|---|---|---|
| setup.rs:262 | `ui.checkbox(model_name)` | `ItemRow::new("setup.models.<model raw>", name).lead(Toggle).menu_room(false).click_toggles()` | no text change | V row surface |
| obstacles.rs:266-296 | horizontal, checkbox, `selectable_label` | `ItemRow::new("setup.obstacles.<raw>", name).lead(Toggle{ENABLE_HOVER}).selected(..).name_hover("Click to edit…").summary(row_summary(..))` | hovers kept | V selected fill |
| obstacles.rs:300-302 | indented summary label | `.summary(..)` of the row | small muted kept | V |
| obstacles.rs:421 | horizontal Apply/Cancel/Delete | `ButtonRow` with the three `Button`s and the two `is_new` hover pairs, `DELETE_HOVER` | danger variant kept | no |
| stock_changes.rs:318-370 | checkbox, name, volume label | `ItemRow::new("setup.stock_changes.<raw>", name).lead(Toggle).trailing_text(volume_label, VOLUME_HOVER).summary(..)` | Move up/down items kept | V |
| stock_changes.rs:394-396 | summary label | `.summary(..)` | kept | V |
| stock_changes.rs:427 | title strong muted | `SectionHeader::new(title).show(ui)` | "New stock change" / "Edit stock change" | V |
| stock_changes.rs:457 | frame caption | `OneLine::new(..).detail(FRAME_HOVER)` | kept | no |
| stock_changes.rs:500 | horizontal Apply/Cancel | `ButtonRow` | hovers kept | no |
| stock_changes.rs:551, 584 | italic muted empty text | `OneLine::new(..)` | italic goes | V |
| stock_changes.rs:582 | "Outlines" label | `SectionHeader::new("Outlines").small_caps().hover(hover)` | kept | V |
| stock_changes.rs:592 | `ui.checkbox(m.name)` | `ItemRow::new("<salt>.outlines.<model raw>", name).lead(Toggle).menu_room(false).click_toggles()`; `draw_outline_pick` takes `salt: &str` as `draw_mesh_pick` does (stock_changes.rs:544) | no | V |
| machine_panel.rs:424-440 | raw `DragValue` | `PropRow::number` with `NumberSpec::new(0.001).range(..).keep_out_of_range().max_decimals(4)` | no | no |
| machine_panel.rs:498 | Load/Clear row | `ButtonRow` (quiet buttons); `AfterPick::LoadGrblSettings` stays in the file (F218) | no | V button style |
| machine_panel.rs:527, 668 | status labels | `OneLine::new(..)` | weak → muted | no |
| machine_panel.rs:539 | danger line | `OneLine::new(..).color(tokens::DANGER)` | DANGER kept | no |
| machine_panel.rs:546 | "Will apply:" | `SectionHeader::new("Will apply").small_caps()` | colon goes | V |
| machine_panel.rs:548-643 | bullet labels | one `DataTable::new("grbl_import")`, §2.5 | each hover kept | V |
| tool.rs:46 | tool label, faint | `OneLine::new(label).color(tokens::TEXT_FAINT)` | kept | no |
| tool.rs:59 | "Cannot apply: {e}" ERROR | `Banner::new(Role::Danger, ..)` | stronger, not weaker | V |
| tool.rs:62-82 | horizontal mark, Apply, Revert | `ButtonRow::new().lead("\u{25CF} Not applied", tokens::CAUTION).button(Button::primary("Apply").enabled(ok).disabled_reason(refusal), ..).button(Button::quiet("Revert"), ..)` | the exact text "● Not applied" stays (s4 test) | V Apply primary |
| tool.rs:223 | caution line | `OneLine::new(..).color(tokens::CAUTION)`, full text on hover | CAUTION kept | no |
| tool.rs:262-276 | raw `DragValue` | `PropRow::number` with `NumberSpec::new(0.1).range(..).keep_out_of_range().length_units(units)` | no | no |
| tool.rs:441, 523 | "Cutter geometry", "Cross-Section Preview" | `SectionHeader::new(..).show(ui)` | V header style | V |
| head.rs:160 | "Preset" plus buttons | `ButtonRow::new().lead("Preset", TEXT_MUTED)` plus one button for each `MachineHead::PRESETS` entry, `PRESET_HOVER` | V muted | V |
| head.rs:186 | caption | `OneLine::new(..).detail(FIXED_HOVER)` | the anchor text of h2 stays | no |
| head.rs:224 | Apply head / Cancel | `ButtonRow` | hovers kept | no |
| head.rs:247-248 | shoe caption plus Remove | `list_line(ui, text, TEXT_MUTED, SHOE_HOVER, &[("Remove", hover)])` [C: `list_box.rs`] | kept | V size |
| model_sim_panels.rs:387 | two close buttons | `ButtonRow` with both `.enabled(..)` and hovers | kept | wraps at 240 |
| model_sim_panels.rs:564-575 | dot, name, tool name | `ItemRow::new("inspector.simulation.toolpaths.<raw>", name).lead(Dot(color)).selected(is_current).summary(tool_name).menu_room(false).trailing_ui(toolpath_row_controls::WIDTH, ..)` | the current boundary uses the selected fill, not WHITE bold | V |
| model_sim_panels.rs:593 | indent plus row controls | inside `trailing_ui` of that row | eye id unchanged | V |
| model_sim_panels.rs:620 | "Jump to start" | `ui.add(Button::quiet("Jump to start"))` | kept | V style |

`toolpath_row_controls.rs` gets `pub const WIDTH: f32`, the sum of its eye and its two 18-point buttons (line 61) plus spacing, written as an expression of those sizes [C: `toolpath_row_controls.rs:54-61`].

### 2.5 The GRBL preview table

The rule "tabular data renders through `DataTable`" decides it: yes, a `DataTable`.
The ic2 sentry alone does not force it (`machine_panel.rs` is not in `TABLE_SURFACES`, `tabular_data_reads_one_table_ic2.rs:297`) [C].

- One `DataRow::value(name, value).unit(unit)` for each fact: Accel X/Y/Z, Junction dev ($11), Max rate X/Y/Z, Arc tol ($12), Controller, S range ($31/$30) or $30, Tool change ($341), Spindle delay ($394), Mist output.
- Max Feed: `DataRow::change("Max Feed", cur, new, delta)`.
- "(advisory)" and "(info only)": `.status(Role::Info, "advisory")` / `"info only"`.
- `ignores_m6`: `.status(Role::Caution, "M6 ignored")` with the hover kept. This adds a warning colour (Q1, operator).
- The ignored count: `DataRow::record("{n} unrelated $ settings ignored")`.
- Every existing hover string moves to `.hover(..)` unchanged.

### 2.6 Automation ids

- New: `setup.models.<model raw>` (Row) and `.enabled` (Field).
- New: `setup.obstacles.<raw>` (Row) and `.enabled`; `setup.stock_changes.<raw>` (Row) and `.enabled`.
- New: `<salt>.outlines.<model raw>` (Row) and `.enabled`, under the salt the editor passes.
- New: `inspector.simulation.toolpaths.<raw>` (Row). The eye `….<raw>.eye` (toolpath_row_controls.rs:35) stays; it is now a child of the row id.
- Kept: `setup.obstacles.<raw>.more|.context`, `setup.stock_changes.<raw>.more|.context`, `rail.setup.models.<index>` and the rail tool ids (the rail migration keeps every caller id; Q5).
- Gone: none. `ButtonRow`, `Button` and `DataTable` record none.

## 3. Edit list (one part = one implementer; the lead runs every viz source-scan test after each part, L8)

Gate G(file) = `cargo test -p rs_cam_viz -q --test the_inspector_draws_only_kit_rows_w6` plus each test that names the file (§4.3), through `scripts/cargo_lane.sh`, with `timeout`.

### P6a: kit rows and the setup lists (about 100 calls)

Owned: `components/item_row.rs` (new), `components/mod.rs`, `components/button.rs`, `components/CLAUDE.md`, `ui/setup_panel.rs`, `properties/obstacles.rs`, `properties/stock_changes.rs`, `properties/setup.rs`, the w6 test, the new test `tests/the_setup_lists_are_kit_rows_p6.rs`.

1. Write `ItemRow`, `ButtonRow` and their unit tests (§4.1). Gate: `cargo test -p rs_cam_viz -q --lib components::`.
2. Move the rail to `ItemRow`; delete `fn list_row` in `setup_panel.rs`. Gate: the rail tests that read `rail.setup.` (`rg -l "rail.setup" crates/rs_cam_viz/tests`).
3. Convert `obstacles.rs` (rows, summary, button row). Gate: G(obstacles) plus `the_viewport_dock_reaches_every_option_g_vpdock`.
4. Convert `stock_changes.rs` (rows, editor, both picks; `draw_outline_pick` takes `salt`). Gate: G(stock_changes) plus `--test` for obstacles again (it calls the picks).
5. Convert `setup.rs:262`; delete the comment at 252-255. Gate: G(setup) plus `setup_deletion_routes_wp28`.
6. Add `("setup.rs", "pub fn draw(")`, `("obstacles.rs", "fn draw_row")`, `("stock_changes.rs", "fn draw_outline_pick")` to `FILES` (w6:62). Rewrite the doc lines 33-38. Gate: w6.
7. Write `the_setup_lists_are_kit_rows_p6.rs`. Gate: that test.

### P6b: machine and head (about 70 calls)

Owned: `components/number.rs` (`max_decimals` only), `properties/machine_panel.rs`, `properties/head.rs`, the w6 test, `component_contracts_up2.rs`, `tabular_data_reads_one_table_ic2.rs`.

1. Add `NumberSpec::max_decimals` and its unit test. Gate: `--lib components::number`.
2. Junction row to `PropRow::number`. Delete the `machine_panel.rs` row of `RAW_DRAG_VALUE_ALLOWANCE` (up2:883). Gate: `component_contracts_up2`.
3. GRBL preview to `ButtonRow`, `OneLine`, `SectionHeader`, `DataTable`. Delete the `machine_panel.rs` row of `HAND_ROLLED_EMPHASIS` (up2:693) when its chain count is 0. Add `("ui/properties/machine_panel.rs", N)` to `TABLE_SURFACES` (array length 4 → 5), N = the measured count of `DataTable::new(` plus `DataRow::` after the edit. Gate: up2, ic2, `file_dialogs_run_off_the_frame_f218`, `the_machine_list_is_one_list_s4`, `panel_drafts_leave_egui_memory_ui09`.
4. Convert `head.rs`. Gate: `the_head_and_shoe_rows_fit_the_rail_h2`.
5. Add `("machine_panel.rs", "fn draw_grbl_import")`, `("head.rs", "fn draw_shoe")` to `FILES`. Gate: w6.

### P6c: tool and simulation (about 80 calls)

Owned: `components/number.rs` (`length_units`), `components/value_row.rs` (the shared fn), `properties/tool.rs`, `properties/model_sim_panels.rs`, `ui/toolpath_row_controls.rs` (`WIDTH` only), the w6 test, up2.

1. Add `NumberSpec::length_units` and `length_entry`; `value_row.rs` calls it. Gate: `--lib components::`.
2. Diameter row to `PropRow::number`. Delete the `tool.rs` row of `RAW_DRAG_VALUE_ALLOWANCE`. Gate: up2.
3. The rest of `tool.rs` (§2.4). Gate: `the_tool_saves_to_a_catalog_list_s4`, `the_inspector_text_is_bounded_ic1`.
4. `model_sim_panels.rs` (§2.4). Gate: `file_dialogs_run_off_the_frame_f218`, `viewport_draws_selected_only_wp27`.
5. Add `("tool.rs", "fn draw_save_to_library")`, `("model_sim_panels.rs", "fn draw_simulation_panel")` to `FILES`. Rewrite the w6 doc: all inspector files are kit-only. Gate: w6.

After each part the lead runs: every viz `--test` that reads source, `the_inspector_text_is_bounded_ic1`, `cargo test -p rs_cam_viz -q --lib` (`-j 4`, `--test-threads 2`), and the full clippy.

## 4. Sentries and injections

### 4.1 New tests

- `item_row.rs` unit: `an_item_row_records_its_row_and_its_toggle_p6`: a toggle row at id `t.9`; the snapshot holds `t.9` (Row) and `t.9.enabled` (Field).
- `item_row.rs` unit: `an_item_row_keeps_the_menu_square_free_p6`: a 200-character name at 240 and 340; the name rect ends at or before `right − ROW_DENSE`; the row rect width ≤ available.
- `button.rs` unit: `a_button_row_wraps_in_a_narrow_panel_p6`: three buttons at 120 points; the content width ≤ 120; the labels paint in order.
- `tests/the_setup_lists_are_kit_rows_p6.rs`: a setup with models of raw ids 7 and 3 (in that order), one obstacle and one stock change; `properties::draw` at 240 and 340. It asserts the ids of §2.6, the `.more` ids, and content ≤ inner (the h2 `measure` shape).

### 4.2 Injections that must go red

1. Put `ui.label("x");` back into `obstacles.rs` `draw_row` → w6 red.
2. Delete the `<id>.enabled` record in `ItemRow` → `an_item_row_records_its_row_and_its_toggle_p6` red.
3. Remove `− ROW_DENSE` from the name width in `ItemRow` → `an_item_row_keeps_the_menu_square_free_p6` red.
4. Key the setup model row by the loop index → `the_setup_lists_are_kit_rows_p6` red (it expects `setup.models.7` first).
5. Put a raw `egui::DragValue::new` back into `tool.rs` → `a_labelled_numeric_row_is_the_kit_element_ui10` red (allowance 0).
6. Remove two GRBL `DataRow`s → ic2 red (below N).
7. Use `ui.horizontal` in `ButtonRow::show` → `a_button_row_wraps_in_a_narrow_panel_p6` red.

### 4.3 Existing sentries that name touched files [C]

- setup.rs: `setup_deletion_routes_wp28` (anchor `pub fn draw(`).
- obstacles.rs: `the_viewport_dock_reaches_every_option_g_vpdock:937`.
- machine_panel.rs: `component_contracts_up2:724,891`, `the_machine_list_is_one_list_s4:305`, `panel_drafts_leave_egui_memory_ui09`, `file_dialogs_run_off_the_frame_f218:113,153`.
- tool.rs: `component_contracts_up2:903`, `the_tool_saves_to_a_catalog_list_s4:350,360` (exact "● Not applied"), `the_inspector_text_is_bounded_ic1:519`.
- head.rs: `the_head_and_shoe_rows_fit_the_rail_h2:202` (anchor "Fixed parts, from the holder face up", matched with `contains` on the galley job text).
- model_sim_panels.rs: `file_dialogs_run_off_the_frame_f218:152`; `toolpath_row_controls.rs`: `viewport_draws_selected_only_wp27:334`.

### 4.4 IC1 caps that can move (`the_inspector_text_is_bounded_ic1.rs:504-530`) [C]

Setup 17, Tool 17, Machine 17, Model 2D 4, Model 3D 11. Each is the measure with no margin. [I] Setup can move only when the fixture holds models (the summary line). Tool and Machine should hold: the GRBL section is closed and the fixture has no refusal. Model 2D/3D can rise by 1 when the close buttons wrap. A move equal to the measure is allowed with a dated comment; ask before a larger move (§5 of the parent).

## 5. Captures (lead, release binary from HEAD, 1400 × 700, `dome_job_obstacle.toml`)

- P6a: the Setup panel with one obstacle and one stock change, list closed; then each editor open with an outline pick; the rail with a model row.
- P6b: `set_ui_view select=machine` with "Import GRBL $$" open and a pasted dump that holds `$341=4`; the head section with the dust shoe.
- P6c: the Tool panel modified, then modified with a refusal; the model panel of a 2D model with open shapes; the Simulation panel after a run.

## 6. Stop rules (in addition to parent §5)

- Stop when a part needs a file outside its owned list.
- Stop when any warning, refusal or caution text loses its colour or its hover. `Banner` and `Role::Caution` may only make it stronger.
- Stop when the "● Not applied" text or the h2 anchor text must change.
- Stop when `ItemRow` needs a second public layout mode (a third lead kind is allowed; a two-column row is not).
- Stop when the edits of `draw_simulation_panel` need a change of sim state or playback logic (Stage 7).
- Stop at 30 % over the call budget of the part.

## 7. Open questions

1. OPERATOR. The GRBL row of `$341=4` gets a Caution status "M6 ignored". Recommend yes: the export warns already, and the preview should say it first.
2. Lead. The tool Apply becomes `Button::primary` with the refusal as `disabled_reason`, and the refusal line becomes a Danger `Banner`. Recommend yes.
3. OPERATOR. The Simulation boundary row: the tool name moves to the summary line, the eye/C/R move to the row end, and the current boundary uses the selected fill (not white bold). Recommend yes.
4. Lead. The parent Stage 7 stop rule and `draw_simulation_panel`: recommend that a kit-only change is in P6 scope.
5. Lead. The rail ids stay keyed by index (`rail.setup.models.<index>`). Recommend that they stay in P6 and a later item rekeys them.
6. OPERATOR. "Cutter geometry", "Cross-Section Preview", "Will apply", "Outlines" and the stock-change form title become `SectionHeader`s. Recommend yes.

## Evidence (for the lead)

### E1. Raw-call count at HEAD (Python port of the w6 scanner; code only, identifier boundaries)

| File | Raw calls | Sites |
|---|---|---|
| setup.rs | 1 | 262 `ui.checkbox(` |
| obstacles.rs | 4 | 266, 300, 421 `ui.horizontal(`; 302 `ui.label(` |
| machine_panel.rs | 18 | 16 × `ui.label(` (527-668); 498 `ui.horizontal(`; 431 `DragValue::new(` |
| tool.rs | 8 | `ui.label(` 46, 59, 63, 223, 441, 523; 62 `ui.horizontal(`; 271 `DragValue::new(` |
| stock_changes.rs | 11 | `ui.label(` 348, 396, 427, 457, 551, 582, 584; `ui.horizontal(` 318, 394, 500; 592 `ui.checkbox(` |
| head.rs | 5 | `ui.label(` 160, 186, 248; `ui.horizontal(` 224, 247 |
| model_sim_panels.rs | 7 | `ui.label(` 565, 573, 574; `ui.horizontal(` 387, 564, 593, 620 |
| total | 54 | |

E3 of the parent counted setup 4 and obstacles 5; P5 removed the difference [I].

### E2. Why two new parts and not one or three

- `list_box::list_row` draws on a `ListBox` surface, takes `Act` buttons and records no automation [C: `list_box.rs`]. A setup list row needs a toggle, a select click, a `RowMenu` and a Row record. Extending `list_row` gives two shapes in one fn.
- The private `setup_panel.rs:430 list_row` already has the surface, the menu square and the Row record [C]. It lacks the toggle, the trailing slot and the summary. Promotion gives one renderer for the rail and the inspector.
- `list_line` (no surface, quiet buttons at the right) fits the head shoe caption exactly; it needs no new part [C].
- Seven sites put kit `Button`s in a raw `ui.horizontal` [C: §2.4]. `ButtonRow` removes the raw call and adds the wrap that a 240-point rail needs.
- Rejected: a `ui.horizontal` allowance in `RAW_ALLOWED` (the brief keeps it empty); `toolpath_row_controls::draw` owns its own `ui.horizontal` (moves the raw call out of the scan, so it hides it).

### E3. The two raw `DragValue`s

- machine_panel.rs:424-440: `max_decimals(4)`; the UI-10 comment says the kit has no dial [C]. up2:891 allows 1 [C].
- tool.rs:255-276: parser `size_units::parse_length_entry`, imperial formatter `size_units::entry_text`; the comment says the kit has no entry formatter [C]. up2:903 allows 1 [C].
- `value_row.rs:150 length_units` already owns the same rule for `ValueRow` [C]. `rg "ValueRow::new"` finds no caller outside `value_row.rs` [C]; one shared fn keeps one owner.
- up2 enforces equality (`the_raw_drag_value_allowance_is_not_vacuous_ui10`, `assert_eq!(found, *allowed)`) [C], so the allowance rows must go in the same step.

### E4. Refusal text and IC1

- IC1 rule 1: a galley may wrap only when its colour is `tokens::DANGER` (`may_wrap`, ic1:72) [C].
- `Banner` paints its message with `text::body_strong`, not DANGER (notice.rs:463-466) [C]. A wrapped tool refusal in a Banner would break rule 1 in a fixture with a refusal. No IC1 fixture holds a tool refusal: the bad states set selects toolpaths only (`inspector_bad_states/mod.rs:624,637`) [C]. Obstacles and stock changes use the same Banner now [C].
- `OneLine` truncates and shows the full text on hover (line.rs:5-6, 52-57) [C]. egui keeps the full text in `galley.job.text`, so the h2 `contains` anchor still matches a truncated caption [I].

### E5. Tests that read changed texts [C: `rg` under `crates/rs_cam_viz/tests`]

- "● Not applied": `the_tool_saves_to_a_catalog_list_s4.rs:18,350,360`.
- "Will apply:": `component_contracts_up2.rs:726` (the HAND_ROLLED_EMPHASIS reason).
- "Fixed parts, from the holder face up": `the_head_and_shoe_rows_fit_the_rail_h2.rs:202`.
- No test reads "Cannot apply", "Outlines", "Cutter geometry", "Cross-Section Preview", "Jump to start", "No GRBL settings", "Apply import" or "Load from file".

### E6. Sentry facts

- w6 `FILES` at line 62; P5 entries at 72-73; the non-vacuity check `sources.len() >= FILES.len() + 14` at 354 [C]. Each new entry adds one source and one to `FILES.len()`, so the check holds [I].
- ic2 `TABLE_SURFACES: [(&str, usize); 4]` (line 297) counts `DataTable::new(` plus `DataRow::` and asserts `sites >= min` [C].
- up2 `HAND_ROLLED_EMPHASIS` (693) and `RAW_DRAG_VALUE_ALLOWANCE` (883) both assert equality [C].
- `MachineHead::PRESETS` is `["Bare collet", "Dust shoe"]` (core `machine/head.rs:393`) [C]; two buttons plus "Preset" wrap at 240 under `ButtonRow` [I].

## Rulings (lead, 2026-12-16)

- **L19 (Q2).** Yes. The tool Apply is `Button::primary`; a refusal is its
  `disabled_reason` and a Danger `Banner`. The refusal text stays visible
  with no hover.
- **L20 (Q4).** Yes. A kit-only change of `draw_simulation_panel` is in P6.
  A change of what the Simulation inspector shows stays in Stage 7.
- **L21 (Q5).** Yes. The rail ids stay keyed by index in P6. A new
  inspector row id is keyed by the entity id (L17).
- **L22 (Q1, Q3, Q6: built as recommended, the operator rules from the
  captures).** Each is visible and can go back in one edit:
  - Q1: the GRBL preview row of `$341=4` gets the Caution status
    "M6 ignored". It adds a caution; it hides none.
  - Q3: the Simulation boundary row takes the `ItemRow` layout.
  - Q6: the five captions become `SectionHeader`s.
- **L23.** The split P6a, P6b, P6c stands, one implementer for each, in
  that order. The lead runs every viz source-scan test after each part.
