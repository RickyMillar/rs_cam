# GUI fix plan Stage 5: the operation inspector (design)

Date: 2026-12-16. Author: rs-cam-designer. Base: HEAD `c51bb4b59`.
Scope: `FIX_PLAN.md` Stage 5 (F09, F25, M16, F28 part, F07), plus the
Stage 4 carry-overs (M13 rest, the inspector headings, the w6 `FILES`
join; `STAGE4_DESIGN.md` L5, L7, Q9).

Marks: [C] read in the code, [M] measured in a campaign file, [I] inferred.
No number in this file is measured. Each IC1 cap that a part moves is
"lower or raise to the measure"; the implementer measures it.

## 1. Recommendation (five lines)

1. The status line paints the core `OpReport::line()`, and a Blocked line names the finding face (F07, M16).
2. `Details` gets one noun door, `.counted(n, one, many)`. Each drawer header reads "{n} {noun}" (item 3).
3. The two Passes charts go into one "Charts" drawer after the feeds card. The envelope caution stays outside the drawer (F09).
4. The 3D Rough entry rows move from Passes to Linking, "Entry & exit". `placement::field_tab` stays the one owner (F25).
5. A kit `PanelTitle` replaces each `ui.heading`. M13 closes, and the Setup-side files join the w6 scan.

## 2. Decided design

### 2.1 P1: the status line says the reason (F07, M16, item 3 first half)

- Owner of the words: core `OpReport::line()` (`rs_cam_core/src/session/verdict.rs:159`) [C]. Viz invents no verdict word.
- `StatusLine` (`ui/components/status_line.rs`) loses `keep_whole`. It gets one rule [C: `keep_whole` has 8 hits in status_line.rs, 3 in header.rs]:
  - The line has priority over the meta ("n moves").
  - The meta draws only when the whole line and the meta fit.
  - The line truncates at the end. The hover holds the full line, then the details.
  - Each `line()` starts with the verdict words ("Blocked:", "1 to act on:"), so a cut line keeps the signal [C: `line()` at verdict.rs:159].
- `toolpath_panel/header.rs`:
  - `status_word` returns `report.line()` in place of `verdict.word()`.
  - Delete `HeaderRow::keeps_whole` and the `keep_whole(..)` call.
  - The colour still comes from the tone of the verdict.
- Core, `assemble` (verdict.rs:476, the Blocked arm at about lines 545-558) [C]:
  - The Blocked cause is the `face` of the first `VerdictFinding` in `merged.to_act_on` then `merged.notes` with `id == blocking[0]` and `op == Some(report.id)`.
  - If no finding matches, the cause stays `presentation::face(blocking[0])` (the TABLE face).
  - Case (a), no centre-cutting fact: the line changes from "Blocked: Value not set" to "Blocked: Tool fact not stated" [I: face from `from_preconditions.rs:265`].
  - Case (b), a refused tool kind: the line reads "1 to act on: Wrong tool kind" [I: ActOn cause = finding face, verdict.rs:537-543].
- `NotesCounter` popover (`ui/components/notes_counter.rs:43-50`) [C]: `.truncate()` becomes `.wrap_mode(egui::TextWrapMode::Wrap)`. Each note is a full line. The hover keeps the detail.
- The text "Feeds tab" is a dead tab name. Change it to "Passes tab" at:
  - `rs_cam_core/src/compute/not_set.rs:160` [C];
  - `rs_cam_core/src/session/compute/diagnostics.rs:1872` [C];
  - `rs_cam_viz/src/mcp_server.rs:597` and `:1321` (MCP descriptions) [C];
  - `mcp_server.rs:2108`: delete `'feeds'` from the `properties_tab` list [C];
  - `tests/snapshots/mcp_wire_surface.json` follows (regenerate through `mcp_wire_surface_pin`).
- No legacy path: `keep_whole` and `keeps_whole` are deleted, not kept as dead options.

### 2.2 P2: the drawer header has a noun (item 3 second half)

- Owner: `Details` in `ui/components/data_table.rs` (about lines 650-800) [C].
- Delete `Details::count(n)`. Add `Details::counted(n: usize, one: &'static str, many: &'static str)`.
- `header_text()` (line 679) becomes:
  - with a count: "{n} {one|many}" then " · {tail}";
  - with no count: `label` then " · {tail}".
- `label` stays the automation id of the drawer (`WidgetKind::Drawer`). The ids do not change.
- The sites and their words [C: sites; I: words]:

| Site | Label (id) | Header now | Header after |
|---|---|---|---|
| compare.rs:454 `LIMITS_DETAILS` | "Limits" | "Limits · n · k over" | "n limits · k over" |
| compare.rs:736 `RECOMMENDED_DETAILS` | "Recommended" | "Recommended · n" | "n recommended values" |
| compare.rs:379 `NO_NUMBER_LABEL` | "no number" | "no number · n" | "n rows with no number" |
| lineage.rs:274 `LINEAGE_LABEL` | "Lineage" | "Lineage · n" | "n facts used" (Q3) |
| sim_diagnostics.rs:1475 | "Cut groups" | "Cut groups · n" | "n cut groups" |
| selection_section.rs:1515 `SKIPPED_ITEMS` | "Skipped items" | "Skipped items · n" | "n skipped items" |
| feeds_speeds.rs:1073 | "Details" | "Details · n" | "n details" |
| model_sim_panels.rs:309 | "Details" | "Details · n" | "n details" |
| model_sim_panels.rs:506 | "Details" | "Details · n" | "n edits" (tail keeps "k lost") |

- compare.rs:421 (no count, a tail) does not change.
- The words "170 limits, 16 over" in `FIX_PLAN.md` become "170 limits · 16 over". One separator in the kit.

### 2.3 P3: the Passes charts go into one drawer (F09, item 1)

- New state: `PanelState::passes_charts_open: bool` in `state/panels.rs`, next to `card_limits_open` (line 218) [C]. Default `false`. It keeps its value across ops and frames.
- `tabs/passes.rs` new order [C: current order at lines 93-118, 231, 242]:
  1. `draw_start_from`;
  2. the op rows and the regions;
  3. `draw_speed_controls`;
  4. `draw_feeds_recommendation`;
  5. NEW: `Details::new("passes_charts").label("Charts")` with `draw_envelope` then `draw_feeds_chart` inside;
  6. the Rest row.
- `draw_envelope` keeps its signature. Five test callers use it [C: p5d:1019, p17_visual_snapshots:146, the_chart_kit_draws_the_envelope_p17:294, p5c:489, envelope_k2b/mod.rs:99].
- The caution never hides. Add `pub fn draw_notes(ui, notes: &[EnvelopeNote])` in `ui/feeds/envelope.rs`. It draws the existing private `envelope_note` text ("⚠ {first face}", wrap, hover = all notes) [C: envelope.rs:1111, 1165].
  - When the drawer is closed, passes.rs calls `draw_notes` under the drawer header.
  - When the drawer is open, `header()` draws the caution as now. One place at a time.
- The drawer header tail: none. The caution line under it is the count that matters (operator rule: a closed drawer states what matters).
- MCP: a new `set_ui_view` param `passes_charts: Option<DrawerParam>` beside `card_limits` [C: `rs_cam_mcp/src/server.rs:1385`]. Thread it as `card_limits` is threaded:
  - `ui_command.rs:235`;
  - `app/mcp.rs:639`, `:655`;
  - `app/mcp/view.rs:605`, `:896-901`, echo at `:950` (`"passes_charts": bool`);
  - `mcp_server.rs:2125`, `:2142`, and the description at `:2108`;
  - the snapshot `mcp_wire_surface.json`.
- No legacy path: the charts draw in one place only.

### 2.4 P4: the 3D Rough entry lives on Linking (F25, item 2)

- Owner of the tab: `placement::field_tab` (`placement.rs:214`) [C]. Delete the arm at line 241 (`"entry_style" if op == Adaptive3d => Passes`). Add the arm `"entry_style" if op == Adaptive3d => Linking`. Update the doc comment (lines 190-212).
- Move the rows from `surface_3d.rs::draw_adaptive3d_params` (lines 145-216) [C] into a new fn in the same file:
  `pub(crate) fn draw_adaptive3d_entry_rows(ui, cfg: &mut OperationConfig, material: &Material, fields: Fields<'_>)`.
  Rows: "Entry style", then "Ramp angle" + "Entry clearance" (Ramp) or "Helix radius" + "Helix pitch" + "Entry clearance" (Helix). Keys, MCP names, schema and hovers stay.
- Viz `operations/registry.rs`: `OpUiRow` (line 152) gets `entry: Option<EntryRowsFn>`. It is `Some(..)` in `ROW_ADAPTIVE3D` (line 654) and `None` in the 24 other `ROW_*` [C: 25 consts].
- `linking_dressup.rs::draw_linking_params` (line 903), section "Entry & exit" (about line 957) [C]:
  - `entry_applies` true: as now (diagram, `entry_style_row`, ...).
  - `entry_applies` false and `row.entry` is `Some(f)`: call `f`.
  - Then "Lead-in / out" as now.
- UnifiedFinish (Planner, Plunge only) draws no entry rows now and after [C: registry.rs:1177].
- No legacy path: the Passes copy is deleted.

### 2.5 P5 and P6: `PanelTitle`, M13 and the w6 join (Stage 4 carry)

- New kit `PanelTitle` in `ui/components/panel_title.rs`: one call draws the title text in the kit style, then the separator. It records `WidgetKind::Label` with the id `title`.
- Replace each `ui.heading(..)` + separator [C]:

| File:line | Now | After |
|---|---|---|
| setup.rs:42 | "Setup Properties" | "Setup" |
| stock.rs:81 | "Stock Setup" | "Stock" |
| machine_panel.rs:115 | "Machine Setup" | "Machine" |
| post.rs:7 | "Post Processor" | "Post processor" |
| tool.rs:45 | tool name | tool name |
| model_sim_panels.rs:27 | model name | model name |
| model_sim_panels.rs:536 | "Simulation" | "Simulation" |
| obstacles.rs:325 | "New obstacle"/"Obstacle" | same |

- Add `"ui.heading("` to `RAW` in `tests/the_inspector_draws_only_kit_rows_w6.rs` (line 100).
- M13 (setup.rs) [C]:
  - Lines 108-116: delete the row label "XY Method". The `DropDown` takes a full-width row. The closed text is `corner.label()`; the list keeps the long label "Corner Probe (...)".
  - Lines 255-259: "All models (unconstrained)" in `tokens::INFO` becomes "All models" in `tokens::TEXT_MUTED`. The word "(unconstrained)" goes to the hover.
- w6 `FILES` (line 58) gains, each with its anchor fn:
  - P5: setup.rs, stock.rs, post.rs, obstacles.rs, pins/*;
  - P6: machine_panel.rs, tool.rs, stock_changes.rs, head.rs, model_sim_panels.rs.
- Each raw call in a joined file becomes a kit call. `RAW_ALLOWED` stays empty.

## 3. Edit list in order, with a gate after each step

One implementer agent does one part. Do the parts in this order: P1, P2, P3, P4, P5, P6. Run one part at a time: P1, P3 and the MCP snapshot share files, and P5 and P6 share the w6 test.

Gates use `scripts/cargo_lane.sh` and `timeout`. The "viz gate" is:
`timeout 1200 scripts/cargo_lane.sh test -p rs_cam_viz -q --lib -- --test-threads 2`, then each named `--test`.

### P1 (about 90 calls). Files: core `session/verdict.rs`, `compute/not_set.rs`, `session/compute/diagnostics.rs`; viz `components/status_line.rs`, `components/notes_counter.rs`, `properties/toolpath_panel/header.rs`, `mcp_server.rs`, `tests/one_verdict_on_every_surface_s1c.rs`, `tests/the_inspector_bad_states_w0.rs`, the snapshot.

1. Core: the Blocked cause reads the finding face. Add the core unit test `a_blocked_line_names_the_finding_face` in verdict.rs tests.
   Gate: `cargo test -p rs_cam_core -q --lib verdict`.
2. Core: "Feeds tab" → "Passes tab" (2 sites). Gate: `rg -n "Feeds tab" crates/rs_cam_core/src` is empty; `cargo test -p rs_cam_core -q --lib not_set diagnostics`.
3. Viz: `StatusLine` single rule; delete `keep_whole`. Header paints `line()`. Gate: `rg -n "keep_whole|keeps_whole" crates/rs_cam_viz/src` is empty except `components/CLAUDE.md` (edit that line too).
4. Viz: notes wrap. MCP texts and the snapshot. Gate: `--test mcp_wire_surface_pin`.
5. s1c: assert `painted == op.line()`. w0: add the F07 cases. Gate: `--test one_verdict_on_every_surface_s1c`, `--test the_inspector_bad_states_w0`, `--test the_inspector_draws_only_kit_rows_w6`, `--test the_issue_stack_is_capped_w6`, `--test inspector_header_wraps_g_reachwrap`, `--test the_inspector_text_is_bounded_ic1`, then the viz gate and `cargo test -p rs_cam_mcp -q`.

### P2 (about 70 calls). Files: `components/data_table.rs`, `feeds/compare.rs`, `feeds/lineage.rs`, `ui/sim_diagnostics.rs`, `toolpath_panel/selection_section.rs`, `feeds_speeds.rs` (line 1073 only), `model_sim_panels.rs` (309, 506 only), and the 4 tests below.

1. `Details::counted`; delete `count`. Gate: the crate compiles (`cargo check -p rs_cam_viz`) only after step 2.
2. Change the 9 sites. Gate: `rg -n "\.count\(" crates/rs_cam_viz/src/ui` shows no `Details` call.
3. Update the asserts: p29_10:374-376, k8:127, g_ownbound:287, dc5:168. Gate: those 4 `--test`, `--test tabular_data_reads_one_table_ic2`, `--test the_inspector_text_is_bounded_ic1`, `--test component_contracts_up2`, the viz gate.

### P3 (about 110 calls). Files: `tabs/passes.rs`, `feeds/envelope.rs` (`draw_notes` only), `state/panels.rs`, `properties/mod.rs`, `toolpath_panel.rs`, `ui_command.rs`, `app/mcp.rs`, `app/mcp/view.rs`, `rs_cam_mcp/src/server.rs`, `mcp_server.rs`, the snapshot, and the full-app tests below.

1. `passes_charts_open` and the drawer in passes.rs; `draw_notes`. Gate: `--test the_card_states_the_width_assumptions_p13c` (set the flag true first).
2. Set `passes_charts_open = true` in the tests that read a chart: p13c, `a_suggest_button_states_its_value_m14`, `the_nomogram_readout_abstains_g_hoverbound`, `the_corridor_bounds_the_band_g_corridor`, `the_feeds_lock_holds_one_field_w3k`, `inspector_width_is_tab_independent_up4`. Gate: each `--test`.
3. IC1: add the closed case (Passes caps drop to the measure) and keep one open case. Gate: `--test the_inspector_text_is_bounded_ic1`.
4. MCP param and echo. Gate: `cargo test -p rs_cam_mcp -q`, `--test mcp_wire_surface_pin`, the viz gate.

### P4 (about 80 calls). Files: `operations/surface_3d.rs`, `operations/registry.rs`, `toolpath_panel/linking_dressup.rs`, `toolpath_panel/placement.rs`, `properties/tests.rs`, `tests/the_inspector_text_is_bounded_ic1.rs`.

1. New fn and `OpUiRow::entry`. Gate: `cargo check -p rs_cam_viz`.
2. `draw_linking_params` calls it; delete the Passes copy. Gate: `rg -n "a3d_entry" crates/rs_cam_viz/src` hits surface_3d.rs only.
3. `field_tab` arm and its unit test (placement.rs:544-551). Gate: `--lib placement`.
4. w3e test (`properties/tests.rs:1833`) asserts the opposite: 3D Rough Linking HAS "Entry style"; Passes has none. Add the registry test. IC1: 3D Rough Passes drops and Linking rises to the measure. Gate: `--test the_inspector_text_is_bounded_ic1`, `--test the_inspector_draws_only_kit_rows_w6`, the viz gate.

### P5 (about 100 calls). Files: `components/panel_title.rs` (new), `components/mod.rs`, `properties/setup.rs`, `stock.rs`, `post.rs`, `obstacles.rs`, `pins/*`, `model_sim_panels.rs` (headings only), w6 test.

1. `PanelTitle`; replace all 8 headings (tool.rs:45 and machine_panel.rs:115 too: one call each). Add `ui.heading(` to `RAW`. Gate: `rg -n "ui\.heading\(" crates/rs_cam_viz/src/ui/properties` is empty.
2. M13 in setup.rs. Gate: `--test the_inspector_text_is_bounded_ic1` (Setup cap to the measure).
3. Join the P5 files to `FILES`; convert their raw calls. Gate: `--test the_inspector_draws_only_kit_rows_w6`, the viz gate.

### P6 (about 120 calls). Files: `properties/machine_panel.rs`, `tool.rs`, `stock_changes.rs`, `head.rs`, `model_sim_panels.rs`, w6 test.

1. Join each file to `FILES` and convert its raw calls, one file at a time. Gate after each file: `--test the_inspector_draws_only_kit_rows_w6`, plus the sentries that name the file (section 4.3).
2. Final gate: `--test the_inspector_text_is_bounded_ic1`, the viz gate, then the full clippy line from root `CLAUDE.md` (lead only).

## 4. Sentries and injections

### 4.1 New tests

| Part | Test | Asserts | Injection that must go red |
|---|---|---|---|
| P1 | core `a_blocked_line_names_the_finding_face` | A NotReady op with a `PRECOND_NOT_SET` finding of face "Tool fact not stated" has `line() == "Blocked: Tool fact not stated"` | Restore `presentation::face(blocking.first())` |
| P1 | w0 `a_blocked_op_paints_its_reason_f07` | Dome fixture, tool with no centre-cutting fact: the painted status text contains "Tool fact not stated" | Paint `verdict.word()` again in header.rs |
| P1 | w0 `a_wrong_tool_paints_its_reason_f07` | WrongTool case: painted text contains "Wrong tool kind" | Drop the `cause` arm of `line()` for ActOn |
| P1 | `notes_counter` unit `a_note_wraps_not_truncates_m16` | A 200-char note in a 340-pt popover has its last word painted | Restore `.truncate()` |
| P2 | `data_table` unit `a_counted_header_reads_n_noun` | `counted(1,..)` → "1 limit"; `counted(77,..).tail("6 over")` → "77 limits · 6 over" | Swap `one`/`many` in `header_text` |
| P3 | `the_charts_are_one_drawer_f09` | Closed: no envelope plot and no nomogram painted; the caution text IS painted; Speed rows paint above the drawer. Open: both charts paint below the feeds card | (a) skip `draw_notes` when closed; (b) draw the envelope before `draw_start_from` |
| P3 | rs_cam_mcp `passes_charts_view` | `set_ui_view passes_charts=open` parses; the echo carries `passes_charts: true` | Drop the echo key in view.rs |
| P4 | registry `the_entry_rows_follow_the_planner_contract_f25` | `row.entry.is_some()` iff core `EntryContract::Planner` AND the op has the param `entry_style` | Set `entry: None` in `ROW_ADAPTIVE3D` |
| P4 | w3e (changed) | 3D Rough: Linking paints "Entry style"; Passes does not | Leave the Passes copy in place |
| P5 | w6 `RAW` with `ui.heading(` | No properties file calls `ui.heading(` | Put back `ui.heading("Stock Setup")` |

### 4.2 Changed tests

- s1c (`one_verdict_on_every_surface_s1c.rs:253-268`): `painted == op.line()`; `hover.starts_with(&op.line())` stays.
- p29_10:374-376, k8:127, g_ownbound:287, dc5:168: the new header text.
- placement.rs unit test at lines 544-551: Adaptive3d `entry_style` → Linking.
- IC1 caps (`the_inspector_text_is_bounded_ic1.rs`). Each cap that moves:
  - P3: Pocket Passes 44, 3D Rough Passes 40, 3D Finish Passes 32 (lines 465-469); Deep Rough Passes 40 at 340 pt (lines 682-688). They drop.
  - P4: 3D Rough Passes drops; 3D Rough Linking (15) rises.
  - P5: Setup 17, Stock 16, Post 6 (lines 495-520), and every panel with a heading.
  - P6: Machine 17, Tool 17, Model 2D 4, Model 3D 11.
  - Each new cap equals the measure. The caps have no margin.

### 4.3 Existing sentries that name the touched files [C: `grep -rl`]

- header.rs: w6. status_line.rs: the_issue_stack_is_capped_w6, inspector_header_wraps_g_reachwrap.
- compare.rs: g_chartlines, ic2, component_contracts_up2, g_speedsonly, no_surface_matches_a_limit_p29_10, g_chipverdict, no_limit_reads_the_op_type_p29_last, apply_contract_a3.
- passes.rs: w6. envelope.rs: g_chartlines, p17, ic1, p29_10, a3, p19, w2_4, p29_last.
- linking_dressup.rs: ui04, w6. surface_3d.rs: w6, a3, g_pillclamp. placement.rs: w6, the_issue_stack_is_capped_w6.
- machine_panel.rs: f218, the_machine_list_is_one_list_s4, up2, ui09. tool.rs: up2, the_tool_saves_to_a_catalog_list_s4, ic1, fld0405.
- selection_section.rs: ui09, f22, w6. sim_diagnostics.rs: ic2, g_cutcards, dc6, p29_10.
- dc5a asserts that feeds_speeds.rs holds `fn draw_speed_controls(` and `explore::draw_inline(`. P3 keeps both.

### 4.4 Captures (each part)

Fixture: `/home/ricky/.cache/rs_cam_simperf/obst/dome_job_obstacle.toml` [C: toolpath 0 "3D Adaptive 1" (adaptive3d), toolpath 1 "Scallop Finish 2"]. Window 1400 × 700. Rebuild the release binary from HEAD first.

| Part | toolpath_index | properties_tab | Extra |
|---|---|---|---|
| P1 | 0 | passes | edit the tool: clear the centre-cutting fact; capture the header |
| P2 | 0 | passes | `card_limits=open` |
| P3 | 0 | passes | `passes_charts=closed`, then `open` |
| P4 | 0 | linking, then passes | entry style Helix |
| P5 | none | `select=stock`, Setup workspace | setup panel too |
| P6 | none | `select=machine` | tool panel too |

### 4.5 Breaks (state each in the commit)

- P1: the painted status text changes from a word to a line on every op. MCP text "Feeds tab" → "Passes tab". The `properties_tab` description drops 'feeds'.
- P2: drawer header texts change. Automation ids do not change.
- P3: new `set_ui_view passes_charts`. Automation ids `passes.safe_cut.*`, nomogram ids appear only when the drawer is open. New id `passes.charts` (Drawer).
- P4: for 3D Rough, the ids `passes.entry_style`, `passes.ramp_angle`, `passes.entry_clearance`, `passes.helix_radius`, `passes.helix_pitch` become `linking.*`. Field keys and MCP names do not change.
- P5/P6: the heading texts change. A new id `title` per panel.

## 5. Stop rules

- Stop if a step needs Stage 7 (Simulation, Readiness) or Stage 8 (project state, export) code.
- Do not change O1 (the Reach default) or O2 (the pick mode on select).
- Make no core physics change, no limit value change and no feeds number change. P1 changes core text and one cause lookup only.
- Never hide, soften or remove a warning, a limit row or an over-limit count. If the closed Charts drawer hides a caution, stop.
- Stop if the P1 finding lookup finds no `VerdictFinding` for the blocking id on the dome case. Report it; do not add a new finding path.
- Stop if a field changes its key, its MCP name or its schema.
- No viz `match` on a limit enum or a state enum. The colour of the line reads the existing tone function.
- Stop if a part goes over its tool-call budget by 30 %. Report the state.
- Ask the lead before you change a cap by more than the measure.
- No commit. The lead commits by path.

## 6. Open questions

- Q1 OPERATOR (place and text of a warning): the status line drops the whole word "To act on" and paints the line "1 to act on: <face>", cut at the end when narrow. The hover holds the full line. Recommend yes.
- Q2 OPERATOR (place of a warning): the Charts drawer is closed by default. When closed, the envelope caution draws under the drawer header, and "Use suggested" is not on screen. The Recommended drawer of the card keeps its apply buttons. Recommend yes.
- Q3 (lead): the lineage noun. "18 facts used" or "18 lineage facts". Recommend "facts used"; the rows are "facts the generated toolpath used" [C: lineage.rs].
- Q4 (lead): `FIX_PLAN.md` asks for "Ready". Core says "Not generated" for a ready op that has no result, and "Done" after. Recommend the core words; viz invents no word.
- Q5 (lead): the face can show twice, in the status line and in the issue stack. Recommend accept; the issue stack holds the action button.
- Q6 (lead): does the toolpath panel get a `PanelTitle`? Recommend no; the Name row is its title (toolpath_panel.rs:102-103).
- Q7 (lead): the XY datum closed text: `corner.label()` only, or "Probe {corner}". Recommend `corner.label()`; the dropdown hover holds the method.

## Evidence (for the lead)

### E1. State at HEAD per item

| Item | Exists now | Done | Left |
|---|---|---|---|
| 1 charts (F09) | passes.rs:93-114 draws envelope + nomogram FIRST, before `draw_start_from` (line 118) [C] | `card_limits_open` drawer for the card limits [C: panels.rs:218] | the charts drawer, order |
| 2 entry (F25) | 3D Rough entry rows on Passes (surface_3d.rs:145-216); Linking hides "Entry style" for Planner ops (`entry_style_applies()` false) [C] | other ops: entry on Linking [C: field_tab line 242] | the 3D Rough move |
| 3a status line | `StatusLine` paints `verdict.word()`; `keep_whole` for ActOn [C: header.rs `status_word`, `keeps_whole`] | the hover holds `line()` [C] | paint `line()` |
| 3b notes | popover lines `.truncate()` [C: notes_counter.rs:49] | popover width = panel [C: line 38] | wrap |
| 3c nouns | `header_text()` = label · n · tail [C: data_table.rs:679] | tail "k over" on Limits [C: compare.rs:452-457] | `counted` |
| 4 blocked (F07) | Blocked cause = TABLE face "Value not set" (presentation.rs:771) for `PRECOND_NOT_SET` [C: verdict.rs:545-558] | the finding has face "Tool fact not stated" [C: from_preconditions.rs:265] | use the finding face |
| M13 | "XY Method" row label; "All models (unconstrained)" in INFO blue [C: setup.rs:108-116, 255-259] | — | both |
| headings | 8 `ui.heading` sites [C] | toolpath panel has none [C] | `PanelTitle` |
| w6 join | `FILES` holds 8 toolpath-side files [C: w6:58] | — | Setup-side files |

### E2. Why the line, not the word (F07)

- The Tool anchor of `NotSetKind::ToolFact` puts the cause only in the Tool row hover [C: placement W2b rule; from_preconditions.rs:265 `Anchor::Tool`]. The header word "Blocked" is the only red signal on the panel.
- `line()` already exists and the s1c sentry already checks the hover starts with it [C: s1c:253-268]. The change moves an existing core text into the paint. No new text owner.
- The generic TABLE face "Value not set" is correct for the id but says no fact [C: presentation.rs:771]. The finding face is specific and already passes `FACE_MAX_CHARS` [C: verdict.rs:112-113 doc].
- Case (b) already has the cause in `line()` [I], so it needs only the paint change.

### E3. Raw-call counts in the Setup-side files [I: my grep, comment lines left out]

machine_panel 18, stock_changes 11, tool 8, model_sim_panels 7, head 5, obstacles 5, setup 4, stock 3, post 2, pins/* 0. Total P5 about 14; P6 about 49. This sets the P5/P6 split.

### E4. Alternatives rejected

- A1 (P1): keep the word, add a second line for the reason. Rejected: two lines for one fact; a new sentence on the panel (no-clutter rule).
- A2 (P1): a viz table from blocking id to text. Rejected: a viz verdict word; the core owns the faces.
- A3 (P2): keep `count(n)` and add `.noun(..)`. Rejected: two doors to one header; a legacy shape.
- A4 (P3): two drawers, one per chart. Rejected: two clicks; the nomogram reads the envelope candidate (live link), so they belong together [C: passes.rs:108-112].
- A5 (P3): move the caution into the card. Rejected: a warning changes owner; `header()` owns it now.
- A6 (P4): a third tab "Entry". Rejected: `ToolpathTab::applies` is true for every tab [C: mod.rs:361]; a new tab is a larger break than a move.
- A7 (P4): call `draw_adaptive3d_params` from Linking with a flag. Rejected: one fn with two modes; the registry fn pointer is the existing door.

### E5. Size check

- P1 touches core and viz, but each core edit is one arm or one string. It is "tiny" on the core side.
- P2 touches `feeds/` and `properties/`, but each site is one call. It is tiny per site.
- P3 is the largest by threading (11 files), each edit a copy of the `card_limits` path.

## Rulings (lead, 2026-12-16)

- L1 (Q1): yes. The status line paints the core `OpReport::line()` for
  every verdict. FIX_PLAN Stage 5 item 3 ("the reason in words") is an
  operator ruling of 2026-12-12, so this is inside it. The line adds
  words and hides none; a cut keeps the verdict words; the hover holds
  the whole line. The lead checks the capture: if the face in the status
  line and the same face in the issue row below read as clutter, the lead
  rules again before the commit.
- L2 (Q2): the Charts drawer is OPEN by default in this stage. The new
  order alone puts the daily fields first (F09). An open drawer hides
  nothing that shows today ("Use suggested" stays on screen). The default
  (open or closed) is ONE `bool` and WAITS FOR THE OPERATOR as O3. The
  closed state must still be correct and tested: the envelope caution
  draws under the closed header.
- L3 (Q3): "{n} facts used".
- L4 (Q4): the core words ("Not generated", "Done"); viz invents no
  "Ready".
- L5 (Q5): accepted, subject to the capture check of L1.
- L6 (Q6): the toolpath panel gets no `PanelTitle`; its Name row is the
  title.
- L7 (Q7): the closed XY datum text is `corner.label()`.
- L8: one implementer agent per part, in the order P1 to P6, one at a
  time. The lead runs every source-scan test file of viz after each part.

## Rulings on the P1 stops (lead, 2026-12-16)

The P1 agent stopped on two stop rules (`stage5_p1_report.md`).

- L9 (Stop A, the blocking face). A `NOT_READY` row is no finding
  (`class_of`), so the merged list never holds it. The design lookup in
  section 2.1 is void. The door is the one that `waits_on` uses:
  - `OpInput` gets `blocked_by: Option<String>`: the `face` of the first
    diagnostic of the gate list (`diagnose_toolpath_gate`) that
    `refuses_generation` holds. `run_state.rs` owns ONE helper that gives
    the refusing diagnostics; `toolpath_run_state` and `verdict_report`
    both read it.
  - `assemble`, Blocked arm: `blocked_by`, else the table face.
  - `RunState::NotReady` and its wire shape do not change.
  - The line is the same on the GUI, MCP and the CLI (one core owner).
- L10 (Stop B, the move count). L1 is narrowed. Core gets
  `OpReport::status_text()`: the line for `ActOn`, for `Blocked` and for
  a `NotGenerated` op that waits; the verdict word for every other
  verdict. The status line paints it. So "Done" and "Out of date" keep
  the move count as at HEAD. An `ActOn` or `Blocked` line has priority
  over the move count (the HEAD rule K6 for "To act on"); the hover holds
  the count.
- L11 (Finding C). No verdict changes. A `Ready` op with a to-act-on
  finding reads "Not generated". The F07 (b) proof is: the face "Wrong
  tool kind" paints on the panel (the issue stack).
- L12. `PropertiesTabParam::Feeds` (the MCP alias of `passes`) is a
  legacy shape. P3 deletes it with its MCP edits and states the break.

## Rulings on the second P1 stop (lead, 2026-12-16)

- L13 (a failed run). `status_text()` gives the verdict word for a
  `Blocked` op whose run state is `RunState::Failed`. The refusal row of
  the panel owns the refusal on one line (G-E), as at HEAD. `line()` does
  not change. IC1 rule 6 (no painted text over 60 characters) does not
  move.
- L14 (one place for each diagnostic, W2b). The status line is the line
  of the verdict door; it is not a placement. A `Blocked` or `ActOn` op
  paints the FACE of its cause there (60 characters or fewer). The full
  refusal text still paints nowhere. The two sentries that pin "the
  status line reads one word" (`a_selection_refusal_has_one_owner_p4_3`,
  `a_refusal_paints_once_f27`) follow: the status line reads
  `status_text()`, and the full refusal is not painted.
- L15 (truncation). The status line text can truncate at the end at 340;
  its hover holds the whole line. This is the one allowed truncation of
  w3g for this row.
- Open after P1 (F07 b): an op with no result and a wrong tool reads "Not
  generated"; the cause is the hover of the red Tool row only. A change
  of the core line for a `NotGenerated` op with a to-act-on finding is a
  separate part (P1b), not P1.

## Operator rulings (2026-12-16, evening)

- **O3 is closed: the "Charts" drawer of the Passes tab starts OPEN.** The
  built default (`PanelDrafts::passes_charts_open = true`, lead ruling L2)
  stands. No stored state: the drawer starts open in each session.
- **O4 is ruled: a project with no model opens in the Setup workspace.** A
  project with a model opens as it does now. The lead builds it as its own
  part (the workspace at project open and at start; the default table of
  `ViewportState::new` and its sentry follow).

## Rulings on P5 (lead, 2026-12-16)

- **L16. `PanelTitle` records no automation widget.** The wire has no label
  kind. A title is no control, and a record of the kind `row` misleads a
  `get_ui_widgets` filter.
- **L17. A model row of the Setup panel is a list row with a toggle, keyed
  by the model id.** It is no field row: a `PropRow` keyed its id on the
  model name (a text the operator types), which the sentry
  `the_help_key_is_the_param_name_ui04` refuses. The kit gets that row in
  P6. `setup.rs` and `obstacles.rs` join the w6 scan with it.
- **L18. The XY datum row keeps its label "XY Method".** From the capture:
  a list with no label that reads "Front-Left" above the labelled
  "Z Method" row does not say what it sets. The closed text is
  `corner.label()` (L7), so it fits the well at 340; that closes M13.

## Ruling on O4 (lead, 2026-12-16)

- **L24. The workspace follows the project when it opens.** No model:
  Setup (the operator ruling O4). One model or more: Toolpaths, the start
  workspace before the ruling. Reason: the app now starts in Setup, so
  "a project with a model keeps the workspace" left the operator in Setup
  after start-then-open, where the old start gave Toolpaths. One function
  owns it: `registry::workspace_at_open`. Break: an open from Simulation
  or Readiness lands in Toolpaths (before: it kept the workspace). The
  operator can ask for "keep the workspace"; it is one function.
