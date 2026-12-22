# A12: component kit and viz tests

## Summary

- Base: HEAD `e3da54be0`. Facts are from the code unless a line says [I].
- The kit is 36 module rows under `ui/components/`. Callers outside the kit: `button` 47, `chip` 39, `prop_row` 30, `notice` 22.
- Unused by the app: `precedence`, `value_row`, the `KeyValueRow` struct, `SummaryCard`, `CompareRow`/`mrr_row`/`power_bar`.
- `focus_ring::install` has no caller in the app. Only `component_contracts_up2` calls it. The spec (section 9) asks for a ring on every control.
- The kit owns rules, not only widgets: tone to role, severity order, notice collapse and caps, unset number handling, near match, decimals, control choice by count.
- `ui/tokens.rs` is mostly plain data that can export to CSS variables. `theme.rs` only re-exports it.
- `ui/automation.rs` and `app/synthetic_input.rs` serve MCP tools and depend on egui.
- Tests: 216 files. ui behaviour 97, controller rule 37, source scan 31, egui layout 25, core rule 20, render 6. 9 mixed files also scan source text (`+scan`).
- About 57 test files hold rules with no egui need. 97 need an equal web test. 25 die with egui. [I]
- Only `p17_visual_snapshots` uses `egui_kittest`. The `render` class holds 6 files.
- The design spec is partly behind the code: egui version, Danger button fill, "N/A" in tables.
- Two strings break the word rules of `ui/CLAUDE.md`: "above the ceiling" (`sparkline.rs`) and "Results stale" (`freshness.rs`).

## Rows

```jsonl
{"t": "surface", "id": "kit.button", "name": "button", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Button and button row", "states": ["enabled", "disabled with reason", "progress with cancel", "hover"], "size": "S", "variants": "Primary, Default, Quiet, Danger; ButtonRow; progress form", "callers_outside_kit": 47, "src": ["ui/components/button.rs:30"]}
{"t": "surface", "id": "kit.card", "name": "card", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Section header, card frame and modal scrim", "states": ["selected", "hovered"], "size": "S", "variants": "SectionHeader, Card, scrim", "callers_outside_kit": 19, "src": ["ui/components/card.rs:24"]}
{"t": "surface", "id": "kit.chart", "name": "chart", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "2D plane chart (envelope and nomogram)", "states": ["off-scale top"], "size": "L", "variants": "PlaneChart with lines, marks dot/ring/square/diamond, fill", "callers_outside_kit": 3, "src": ["ui/components/chart.rs:430"]}
{"t": "surface", "id": "kit.chart_labels", "name": "chart_labels", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Chart label placement", "states": ["keep clear"], "size": "S", "variants": "label placement and ground", "callers_outside_kit": 3, "src": ["ui/components/chart/labels.rs:61"]}
{"t": "surface", "id": "kit.chip", "name": "chip", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Verdict role, glyph, colour and chip", "states": ["five roles"], "size": "S", "variants": "Role Ok, Caution, Danger, Info, Unknown; StatusChip; ToneSurface Row or PlotMark", "callers_outside_kit": 39, "src": ["ui/components/chip.rs:30"]}
{"t": "surface", "id": "kit.choice", "name": "choice", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Picks the control by the number of choices", "states": ["selected"], "size": "S", "variants": "segmented up to 3, else drop-down", "callers_outside_kit": 18, "src": ["ui/components/choice.rs:14"]}
{"t": "surface", "id": "kit.choice_row", "name": "choice_row", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Segmented choice row", "states": ["selected", "disabled"], "size": "S", "variants": "segmented row that never splits", "callers_outside_kit": 3, "src": ["ui/components/choice_row.rs:29"]}
{"t": "surface", "id": "kit.compare", "name": "compare", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Compare formatting", "states": ["not measured"], "size": "S", "variants": "delta_tag, format_optional; CompareRow, mrr_row, power_bar have no caller", "callers_outside_kit": 2, "src": ["ui/components/compare.rs:19"]}
{"t": "surface", "id": "kit.data_table", "name": "data_table", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Table and closed Details", "states": ["N/A", "status", "hover", "clickable", "details closed"], "size": "L", "variants": "value, measured, not_measured, change, bar, record, note rows; Source column; Details disclosure", "callers_outside_kit": 16, "src": ["ui/components/data_table.rs:295"]}
{"t": "surface", "id": "kit.drop_down", "name": "drop_down", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Drop-down with filter", "states": ["open", "filtered"], "size": "S", "variants": "items, groups, filter", "callers_outside_kit": 17, "src": ["ui/components/drop_down.rs:44"]}
{"t": "surface", "id": "kit.eye", "name": "eye", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Visibility toggle", "states": ["shown", "hidden", "dim"], "size": "S", "variants": "eye, eye_dim", "callers_outside_kit": 4, "src": ["ui/components/eye.rs:44"]}
{"t": "surface", "id": "kit.focus_ring", "name": "focus_ring", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Keyboard focus ring; the app never calls install", "states": ["focused"], "size": "S", "variants": "one global plugin", "callers_outside_kit": 0, "src": ["ui/components/focus_ring.rs:59"]}
{"t": "surface", "id": "kit.format", "name": "format", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "File name slug", "states": [], "size": "S", "variants": "slugify", "callers_outside_kit": 2, "src": ["ui/components/format.rs:10"]}
{"t": "surface", "id": "kit.freshness", "name": "freshness", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Dims a stale result and states why", "states": ["fresh", "stale"], "size": "S", "variants": "banner plus dimmed body", "callers_outside_kit": 3, "src": ["ui/components/freshness.rs:29"]}
{"t": "surface", "id": "kit.histogram", "name": "histogram", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Cut metric distribution", "states": ["empty", "clicked bin"], "size": "M", "variants": "bins, bounds, underflow, overflow", "callers_outside_kit": 1, "src": ["ui/components/histogram.rs:77"]}
{"t": "surface", "id": "kit.item_row", "name": "item_row", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Selectable list row", "states": ["selected", "hovered"], "size": "S", "variants": "lead, name, trailing, summary", "callers_outside_kit": 4, "src": ["ui/components/item_row.rs:45"]}
{"t": "surface", "id": "kit.kv_row", "name": "kv_row", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Old key-value row (only the hover tint is used)", "states": ["not measured"], "size": "S", "variants": "measured, not_measured; row_hover_tint", "callers_outside_kit": 0, "src": ["ui/components/kv_row.rs:38"]}
{"t": "surface", "id": "kit.line", "name": "line", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "One line of text that never wraps", "states": ["truncated with hover text"], "size": "S", "variants": "colour, detail", "callers_outside_kit": 17, "src": ["ui/components/line.rs:16"]}
{"t": "surface", "id": "kit.list_box", "name": "list_box", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Scrollable list box", "states": ["empty", "selected"], "size": "M", "variants": "header, row, placeholder, line, marks, row menu", "callers_outside_kit": 2, "src": ["ui/components/list_box.rs:29"]}
{"t": "surface", "id": "kit.motion", "name": "motion", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Animation durations", "states": [], "size": "S", "variants": "fast, base, slow, leaving, colour mix; used inside the kit", "callers_outside_kit": 0, "src": ["ui/components/motion.rs:26"]}
{"t": "surface", "id": "kit.notes_counter", "name": "notes_counter", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Note count with popover", "states": ["hidden at zero", "open"], "size": "S", "variants": "count button with popover; used by status_line", "callers_outside_kit": 0, "src": ["ui/components/notes_counter.rs:17"]}
{"t": "surface", "id": "kit.notice", "name": "notice", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Messages, empty state and not-measured line", "states": ["empty", "capped", "expanded", "grouped", "not measured"], "size": "M", "variants": "Notice, NoticeStack, Banner, EmptyState, NotMeasured", "callers_outside_kit": 22, "src": ["ui/components/notice.rs:145"]}
{"t": "surface", "id": "kit.number", "name": "number", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Numeric field and its spec", "states": ["unset", "typed", "clamped", "out of range"], "size": "S", "variants": "number_field, optional_number_field", "callers_outside_kit": 17, "src": ["ui/components/number.rs:29"]}
{"t": "surface", "id": "kit.panel_title", "name": "panel_title", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Panel title", "states": [], "size": "S", "variants": "one line heading", "callers_outside_kit": 7, "src": ["ui/components/panel_title.rs:19"]}
{"t": "surface", "id": "kit.pill", "name": "pill", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Count pill", "states": [], "size": "S", "variants": "CountPill", "callers_outside_kit": 2, "src": ["ui/components/pill.rs:46"]}
{"t": "surface", "id": "kit.precedence", "name": "precedence", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Per-op override over a project default", "states": ["inherited", "override"], "size": "S", "variants": "override checkbox over a project default", "callers_outside_kit": 0, "src": ["ui/components/precedence.rs:17"]}
{"t": "surface", "id": "kit.prop_row", "name": "prop_row", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "The inspector field row", "states": ["caution", "danger", "locked", "read-only"], "size": "M", "variants": "numeric, choice, read-only, checkbox, lock, unit, detail, action", "callers_outside_kit": 30, "src": ["ui/components/prop_row.rs:143"]}
{"t": "surface", "id": "kit.provenance", "name": "provenance", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Says where a number comes from", "states": ["compact"], "size": "S", "variants": "VendorLut, Formula, EdgeRadiusFloor, Manual, AutoCorrect, PublishedRule, RepoRule, Inherited", "callers_outside_kit": 7, "src": ["ui/components/provenance.rs:32"]}
{"t": "surface", "id": "kit.row_menu", "name": "row_menu", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Row menu by button and right click", "states": ["open", "disabled item"], "size": "S", "variants": "items, toggle, submenu, rename, duplicate, delete", "callers_outside_kit": 10, "src": ["ui/components/row_menu.rs:185"]}
{"t": "surface", "id": "kit.section", "name": "section", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Layout helpers", "states": [], "size": "S", "variants": "UiExt, param_grid, SummaryCard (no caller)", "callers_outside_kit": 6, "src": ["ui/components/section.rs:21"]}
{"t": "surface", "id": "kit.sparkline", "name": "sparkline", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Per-move metric trace", "states": ["zoom", "pan", "clicked move", "empty"], "size": "L", "variants": "distribution or over-time face, detail modal with zoom and pan", "callers_outside_kit": 2, "src": ["ui/components/sparkline.rs:430"]}
{"t": "surface", "id": "kit.status_line", "name": "status_line", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "One status line with one button", "states": ["status over meta"], "size": "S", "variants": "meta text, button, notes", "callers_outside_kit": 2, "src": ["ui/components/status_line.rs:20"]}
{"t": "surface", "id": "kit.suggest", "name": "suggest", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Apply a suggested value", "states": ["disabled when near match"], "size": "S", "variants": "Field and Recipe scope; recipe has no caller found", "callers_outside_kit": 2, "src": ["ui/components/suggest.rs:55"]}
{"t": "surface", "id": "kit.tab_strip", "name": "tab_strip", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "One-row tab strip", "states": ["selected", "overflow", "badge"], "size": "S", "variants": "full or compact, overflow menu, dot or count badge", "callers_outside_kit": 2, "src": ["ui/components/tab_strip.rs:76"]}
{"t": "surface", "id": "kit.text", "name": "text", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Type scale helpers", "states": [], "size": "S", "variants": "display, subhead, micro, body_strong, numeric, unit, caption, group_thousands", "callers_outside_kit": 13, "src": ["ui/components/text.rs:27"]}
{"t": "surface", "id": "kit.value_row", "name": "value_row", "kind": "kit component", "opens_from": "used by other ui files", "purpose": "Old field rows", "states": ["unset hint", "suggest", "clear"], "size": "S", "variants": "ValueRow, OptionalValueRow", "callers_outside_kit": 0, "src": ["ui/components/value_row.rs:37"]}
{"t": "surface", "id": "kit.tokens", "name": "design tokens", "kind": "token module", "opens_from": "every ui file", "purpose": "Colour, space, size and type values; theme.rs re-exports them", "states": [], "size": "L", "src": ["ui/tokens.rs:33", "ui/theme.rs:76"]}
{"t": "surface", "id": "shell.automation", "name": "widget record", "kind": "automation", "opens_from": "MCP get_ui_widgets", "purpose": "Records id, label, rect, enabled and open state of named widgets", "states": ["open", "disabled"], "size": "M", "src": ["ui/automation.rs:23", "ui/automation.rs:154"]}
{"t": "surface", "id": "shell.synthetic_input", "name": "ui_input sequencer", "kind": "automation", "opens_from": "MCP ui_input", "purpose": "Plays move, click, drag, scroll, key, text and wait as egui events", "states": ["refused"], "size": "S", "src": ["app/synthetic_input.rs:38", "app/synthetic_input.rs:117"]}
{"t": "act", "surface": "kit.row_menu", "label": "row menu item (rename, duplicate, delete, others)", "input": "menu", "writes": "AppEvent from the caller item (the kit pushes it)", "undo": "unknown", "continuous": false, "src": ["ui/components/row_menu.rs:236"]}
{"t": "act", "surface": "shell.synthetic_input", "label": "7 action kinds", "input": "key", "writes": "egui input events (local)", "undo": false, "continuous": false, "src": ["app/synthetic_input.rs:52"]}
{"t": "act", "surface": "kit.histogram", "label": "click a bin (go to first sample)", "input": "button", "writes": "returns clicked_bin to the caller", "undo": false, "continuous": false, "src": ["ui/components/histogram.rs:633"]}
{"t": "act", "surface": "kit.sparkline", "label": "click a move, zoom, pan", "input": "drag", "writes": "returns the move to the caller; local zoom window", "undo": false, "continuous": true, "src": ["ui/components/sparkline.rs:340", "ui/components/sparkline.rs:352"]}
{"t": "read", "surface": "shell.automation", "data": "widget snapshot of the last whole frame", "source": "ui::automation::last_frame", "type": "BTreeMap<String,UiWidgetState>", "bulk": "list", "when": "demand", "query": null, "src": ["ui/automation.rs:170"]}
{"t": "rule", "surface": "kit.chip", "rule": "Core limits::Tone maps to a role: Exceeds Danger, ExceedsAdvisory Caution, Within Ok, NoNumber and NotApplicable Unknown.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/chip.rs:49"]}
{"t": "rule", "surface": "kit.chip", "rule": "A plot mark is CAUTION colour when the tone exceeds, else muted text colour.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/chip.rs:77"]}
{"t": "rule", "surface": "kit.chip", "rule": "Severity order is Danger, Caution, Unknown, Info, Ok.", "owner": "viz_ui", "kind": "order", "sentry": null, "src": ["ui/components/chip.rs:135"]}
{"t": "rule", "surface": "kit.chip", "rule": "Each role except Info has a glyph, so colour is not the only channel.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/chip.rs:120"]}
{"t": "rule", "surface": "kit.notice", "rule": "A notice stack collapses identical role, text and group, sorts by severity and then caps; every Danger shows past the cap.", "owner": "viz_ui", "kind": "order", "sentry": null, "src": ["ui/components/notice.rs:193"]}
{"t": "rule", "surface": "kit.notice", "rule": "The issue stack shows at most 3 rows and the default stack 4; an overflow line states the true total.", "owner": "viz_ui", "kind": "view", "sentry": "the_issue_stack_is_capped_w6", "src": ["ui/components/notice.rs:158", "ui/components/notice.rs:133"]}
{"t": "rule", "surface": "kit.provenance", "rule": "Each provenance kind has one fixed label and glyph, for example \"repo rule, no source\".", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/provenance.rs:80"]}
{"t": "rule", "surface": "kit.number", "rule": "An unset optional field shows empty text or a dash; the client never stores a placeholder number and clamps a typed value.", "owner": "viz_ui", "kind": "validation", "sentry": null, "src": ["ui/components/number.rs:245"]}
{"t": "rule", "surface": "kit.number", "rule": "A current value within 1 percent of the recommendation is a near match.", "owner": "viz_ui", "kind": "derivation", "sentry": null, "src": ["ui/components/number.rs:347"]}
{"t": "rule", "surface": "kit.number", "rule": "The suggest hover text states the value and a clamp note.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/number.rs:352"]}
{"t": "rule", "surface": "kit.number", "rule": "A NumberSpec sets speed, range, decimals, unit and whether an out-of-range stored value stays.", "owner": "viz_ui", "kind": "validation", "sentry": null, "src": ["ui/components/number.rs:29"]}
{"t": "rule", "surface": "kit.compare", "rule": "A missing, non-finite or zero value shows a dash; decimals depend on the field precision.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/compare.rs:19"]}
{"t": "rule", "surface": "kit.compare", "rule": "A ratio within 5 percent shows \"almost equal\", else an up or down multiplier.", "owner": "viz_ui", "kind": "derivation", "sentry": null, "src": ["ui/components/compare.rs:35"]}
{"t": "rule", "surface": "kit.data_table", "rule": "An unmeasured table value shows \"N/A\", not zero.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/data_table.rs:48"]}
{"t": "rule", "surface": "kit.choice", "rule": "A fixed list of 3 or fewer choices is segmented; else it is a drop-down.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/choice.rs:22"]}
{"t": "rule", "surface": "kit.row_menu", "rule": "Rename and Duplicate come after a separator, and Delete is last in Danger colour.", "owner": "viz_ui", "kind": "order", "sentry": "rail_row_menus_stage2", "src": ["ui/components/row_menu.rs:236"]}
{"t": "rule", "surface": "kit.prop_row", "rule": "A field row draws a state only for Caution and Danger.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/prop_row.rs:115"]}
{"t": "rule", "surface": "kit.freshness", "rule": "A stale result shows a reason banner and a body at half opacity.", "owner": "viz_ui", "kind": "freshness", "sentry": null, "src": ["ui/components/freshness.rs:70"]}
{"t": "rule", "surface": "kit.histogram", "rule": "A share below 0.5 percent shows \"<1 %\"; decimals of a value depend on its size.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/components/histogram.rs:672", "ui/components/histogram.rs:682"]}
{"t": "rule", "surface": "kit.histogram", "rule": "The kit decides on which side of a bound a value is and where the bound mark goes.", "owner": "viz_ui", "kind": "derivation", "sentry": null, "src": ["ui/components/histogram.rs:481", "ui/components/histogram.rs:538"]}
{"t": "rule", "surface": "kit.sparkline", "rule": "The kit splits a trace at its bounds and names the side below, within or above.", "owner": "viz_ui", "kind": "derivation", "sentry": null, "src": ["ui/components/sparkline.rs:369", "ui/components/sparkline.rs:901"]}
{"t": "rule", "surface": "kit.format", "rule": "A file name keeps ASCII letters, digits, \"-\", \"_\" and \".\"; other characters become \"_\".", "owner": "viz_ui", "kind": "validation", "sentry": null, "src": ["ui/components/format.rs:10"]}
{"t": "rule", "surface": "shell.synthetic_input", "rule": "The sequencer refuses the whole batch for a bad count, point, click count, wheel delta or wait.", "owner": "viz_ui", "kind": "refusal", "sentry": null, "src": ["app/synthetic_input.rs:117"]}
{"t": "rule", "surface": "shell.automation", "rule": "Widget ids are dotted; a duplicate id gets a suffix.", "owner": "viz_ui", "kind": "view", "sentry": null, "src": ["ui/automation.rs:183"]}
{"t": "rule", "surface": "kit.tokens", "rule": "Every colour is a token; the count of colour literals outside tokens can only fall.", "owner": "viz_ui", "kind": "view", "sentry": "panels_read_the_token_module_up1", "src": ["crates/rs_cam_viz/tests/panels_read_the_token_module_up1.rs:1"]}
{"t": "rule", "surface": "repo", "rule": "Each folder CLAUDE.md under src names real files and every file of its folder.", "owner": "viz_ui", "kind": "validation", "sentry": "folder_maps_name_real_files_f140", "src": ["crates/rs_cam_viz/tests/folder_maps_name_real_files_f140.rs:1"]}
{"t": "rule", "surface": "repo", "rule": "The MCP wire surface equals a checked-in snapshot.", "owner": "viz_controller", "kind": "validation", "sentry": "mcp_wire_surface_pin", "src": ["crates/rs_cam_viz/tests/mcp_wire_surface_pin.rs:1"]}
{"t": "rule", "surface": "repo", "rule": "A running viz test reads no planning file and no home path.", "owner": "viz_ui", "kind": "validation", "sentry": "gate_tests_read_no_operator_paths_f155", "src": ["crates/rs_cam_viz/tests/gate_tests_read_no_operator_paths_f155.rs:1"]}
{"t": "hard", "surface": "kit.chart", "what": "Painter-drawn charts with data-to-screen maps and hit tests", "why": "No egui equivalent in plain HTML; SVG or canvas must rebuild the marks, labels and hover rules", "src": ["ui/components/chart.rs:381"]}
{"t": "hard", "surface": "kit.sparkline", "what": "Per-move trace with zoom, pan and seek", "why": "A trace can be long; the data size over a network is not measured here", "src": ["ui/components/sparkline.rs:340"]}
{"t": "hard", "surface": "shell.automation", "what": "The MCP tools get_ui_widgets and ui_input depend on egui rects and events", "why": "A web client needs DOM ids and browser automation, or a new protocol", "src": ["ui/automation.rs:249", "app/synthetic_input.rs:52"]}
{"t": "hard", "surface": "kit.tokens", "what": "Some token values are egui types (Color32, Shadow, FontId, apply functions)", "why": "The values export to CSS; the types and apply code do not", "src": ["ui/tokens.rs:596"]}
{"t": "hard", "surface": "kit.drop_down", "what": "Widget state (filter text, open disclosure) lives in egui memory", "why": "A web client must own this view state", "src": ["ui/components/drop_down.rs:22"]}
```

## Notes

### Components: callers and web library fit

Callers = files outside `ui/components/` that use a symbol of the module (script; comments and test modules removed). The fit column is a judgement [I].

| component | callers | plain web library |
|---|---|---|
| kit.button | 47 | standard; the progress-as-cancel form is an app pattern |
| kit.card | 19 | standard |
| kit.chart | 3 | special: painter plot with data-to-screen map; a web client needs a chart layer |
| kit.chart_labels | 3 | special: label collision avoidance |
| kit.chip | 39 | standard chip; the role and tone mapping is app policy |
| kit.choice | 18 | special rule over standard controls |
| kit.choice_row | 3 | standard segmented control |
| kit.compare | 2 | special: comparison tag |
| kit.data_table | 16 | table is standard; source column and N/A rows are special |
| kit.drop_down | 17 | standard (searchable select) |
| kit.eye | 4 | standard icon toggle |
| kit.focus_ring | 0 | standard: CSS focus-visible replaces it |
| kit.format | 2 | not a component: a filename function |
| kit.freshness | 3 | special: stale result gate |
| kit.histogram | 1 | special: clickable histogram with limit bounds |
| kit.item_row | 4 | standard list item |
| kit.kv_row | 0 | standard; dead compat row |
| kit.line | 17 | standard (CSS ellipsis) |
| kit.list_box | 2 | standard list box |
| kit.motion | 0 | standard: CSS transitions |
| kit.notes_counter | 0 | standard popover badge |
| kit.notice | 22 | banner is standard; the capped, collapsed severity stack is special |
| kit.number | 17 | special: unit-aware optional numeric drag field |
| kit.panel_title | 7 | standard |
| kit.pill | 2 | standard badge |
| kit.precedence | 0 | special: precedence field; no caller |
| kit.prop_row | 30 | special: inspector row with lock, unit slot, limit state and suggest |
| kit.provenance | 7 | special: provenance badge |
| kit.row_menu | 10 | standard context menu; the order rule is app policy |
| kit.section | 6 | standard layout |
| kit.sparkline | 2 | special: per-move trace with limits, seek, zoom and pan |
| kit.status_line | 2 | standard |
| kit.suggest | 2 | special: apply-suggestion button coloured by provenance |
| kit.tab_strip | 2 | tabs are standard; badge rules are app policy |
| kit.text | 13 | standard: CSS type classes |
| kit.value_row | 0 | special; dead compat rows (no caller outside the kit) |

### Tokens

- Plain data (export to CSS variables): `GRID`, `SPACE_1..7` (2,4,8,12,16,24,32), row heights, radii, the `INK_*` ramp, text, surface, accent, status, tint, diagram, chart and lane colours, `SPAN_SCALE`, `CHART_SERIES`, `AXIS_*`, `SIZE_*`, line widths, column widths, motion durations, glyph strings.
- egui-dependent: the `Color32` type, `SHADOW_OVERLAY` (`egui::epaint::Shadow`), the `font_*` helpers (`FontId`), `apply`, `apply_to_style`, `apply_fonts`, `hover_lift`. `SCRIM` is premultiplied alpha.
- `as_unit_rgb` and `from_linear_rgb` serve the wgpu renderer. A web 3D layer needs the same colour-space care. [I]

### Rules that survive a new UI (words, numbers, meaning)

- Five roles, one meaning for each colour; a glyph with each verdict; one tone mapping.
- Not measured differs from zero and from clean. "Not run" is Unknown, not Caution.
- Units and decimals (`components/CLAUDE.md`): mm 2 (coordinates 3), mm/tooth 4, mm/min and RPM 0.
- Every Danger shows; identical rows collapse with a count; the overflow line gives the true total.
- A refusal shows the exact core sentence. A disabled control states its reason.
- One primary action for each screen; Delete is last; a stale result keeps its numbers.
- Pre-flight and export refuse nothing. Verdict words and counts come from `state::freshness::verdict_report`. Limit rows are core `CheckRow`.
- Default view: set values, differences and one status row for each problem; derivation in one closed Details.
- Word list: project, Simulation, Alignment pins, Retract height, Feed height, Feed rate, Delete/Remove, over limit, budget, Stock corner, work zero, out of date, not complete, Run order.
- Behaviour: selected toolpath is the default draw set; Escape keeps the workspace; one menu and key table (`ui/actions.rs`).

### Rules that are about egui

- Kit widget contracts (`impl egui::Widget`, `events: &mut Vec<AppEvent>`), pixel sizes, `TextStyle`, `motion` helpers.
- The focus ring plugin, the automation record doors, font glyph coverage (`glyph_tests.rs`), spec section 10.
- Spec section 7 (3D layer: move palette, height planes, stock, ground) is about the renderer; its meaning rules survive a new renderer. [I]

### Spec and code differences

- Section 10 names egui 0.34.3; `synthetic_input.rs` says egui 0.36.
- Section 4.5 gives the Danger button a transparent fill; `button.rs` uses `TINT_DANGER`.
- `components/` also holds dead compat rows that a web port does not need.

### Test classes

Definitions: `core rule` is true with any UI (core, export, verdict doors). `controller rule` needs `AppController` or the MCP server, not egui. `ui behaviour` drives egui or a pure UI, camera or pick function. `render` uses wgpu. `source scan` reads Rust text. The class is a judgement from the header doc and the main asserts [I]; a mixed file takes its primary class.

Totals (script, 216 files = sum): ui behaviour 97, controller rule 37, source scan 31, egui layout 25, core rule 20, render 6.

| file | class | rule held |
|---|---|---|
| a_2d_op_cuts_a_step_face_p4_d | core rule | 2D op reads the faces of a STEP model |
| a_blocked_result_does_not_read_ok_f20 | ui behaviour | blocked result never reads OK on the card |
| a_bottom_face_into_the_dome_is_to_act_on_s1c | core rule | bottom face into dome is one to-act-on verdict |
| a_box_picks_every_item_it_holds_sel4 | ui behaviour | box in pick mode picks every item held |
| a_box_selects_visible_items_only_sel5 | ui behaviour | box selects only visible items |
| a_camera_motion_eases_and_ends_exactly_cam4 | ui behaviour | camera motion eases and ends exactly |
| a_claimed_row_states_its_claim_on_the_card_g_claimcard | egui layout | Feeds card states an off-size row's claim |
| a_click_on_the_card_name_selects_the_toolpath_g_cardclick | egui layout | click on card name selects the toolpath |
| a_click_picks_the_drawn_item_p2_6 | ui behaviour | click picks the item where drawn |
| a_collision_is_the_same_warning_on_every_surface_q6 | core rule | rapid collision is one warning on all surfaces |
| a_contact_finding_reaches_every_gui_surface_p22_0c | ui behaviour | contact finding reaches every GUI surface |
| a_ctrl_click_removes_the_item_sel3 | ui behaviour | ctrl-click removes the picked item |
| a_floor_reference_change_keeps_the_cut_p3_7 | core rule | floor reference change keeps the cut |
| a_gesture_gives_events_not_writes_v9 | ui behaviour | viewport gestures give events, not writes |
| a_hover_rewrites_face_state_not_the_mesh_d3 | render | hover rewrites face state, not mesh |
| a_job_with_each_finding_exports_and_names_it_on_every_surface_k6 | core rule | each finding exports and is named everywhere |
| a_legend_chip_is_its_switch_and_shows_its_scale_e6 | egui layout | legend chip is its switch and shows scale |
| a_map_row_sits_beside_its_setting_e6 | egui layout | map row sits beside its setting |
| a_new_op_takes_the_first_tool_it_accepts | controller rule | new op takes first tool it accepts |
| a_no_op_feeds_apply_stales_nothing_b19 | controller rule | no-op feeds Apply stales nothing |
| a_one_axis_op_draws_a_bar_k2b | ui behaviour | one free value draws a bar, none nothing |
| a_plot_click_writes_nothing_until_apply_k2b | ui behaviour | plot click writes nothing until apply button |
| a_post_edit_marks_the_project_dirty_ui08 | ui behaviour | post-tab edit marks the project dirty |
| a_suggest_button_states_its_value_m14 | ui behaviour | value-writing button states its value |
| a_tool_size_reads_diameter_and_radius_g_toolsize | ui behaviour | tool size says diameter or radius |
| a_view_preset_gives_one_view_by_key_and_by_mcp_cam9 | controller rule | view preset is one view by key, MCP |
| add_bore_copies_the_selection_p6_7 | controller rule | "Add a Bore" copies the hole selection |
| add_toolpath_via_gui_g_guiadd | controller rule | GUI add-toolpath door behaves as core |
| air_cut_labels_name_their_denominator_lh1 | ui behaviour | air-cut percentage always names its denominator |
| an_arc_move_draws_on_its_arc_r_arc | render | arc move draws on its arc |
| an_empty_queue_offers_add_toolpath_g_emptyadd | ui behaviour | empty queue offers "Add toolpath" |
| an_mcp_camera_pose_lands_in_one_frame_cam9 | controller rule | MCP camera pose lands whole or not at all |
| apply_contract_a3 | controller rule | feeds apply contract: what Apply writes |
| area_regions_overlay_by_area | ui behaviour | By Area overlay shows detected regions |
| awaiting_prior_stock_has_one_shape_d4 | controller rule | awaiting prior stock has one shape everywhere |
| bottom_z_pin_note_g_bottompin | ui behaviour | Bottom Z row notes ignored pinned value |
| boundary_controls_always_visible_g_boundaryinherit | source scan +scan | no dead "Inherit from stock" checkbox |
| chrome_reads_the_kit_up3 | source scan | chrome uses the component set |
| command_registry_surfaces | source scan | command registry MCP rows have MCP tools |
| command_surface_completeness | source scan | command surface complete across both registries |
| component_contracts_up2 | egui layout | kit components keep their spec contracts |
| connector_reads_edge_state_g_connector | ui behaviour | gutter connector reads core edge model |
| cut_metric_cards_read_the_gate_g_cutcards | ui behaviour | cut metric cards read the gate, flip chart |
| cycle_time_basis_g_timeest | ui behaviour | cycle time always travels with its basis |
| cycle_time_names_its_causes_u3 | ui behaviour | weak cycle time names causes and remedy controls |
| depth_beyond_stock_cautions_g_depthstock | core rule | depth beyond stock cautions, never blocks |
| dressup_field_names_are_published | source scan | MCP description names every dressup field |
| effects_are_stamped_wp19 | controller rule | every Effects answer reaches the view |
| egui_draw_sites_write_through_commands_wp6 | source scan | egui draw sites write through commands |
| escape_never_changes_the_workspace_r5 | ui behaviour | Escape closes one surface, keeps workspace |
| every_add_door_takes_one_model_and_tool_q7 | controller rule | GUI and MCP add doors pick alike |
| every_depth_shows_its_reference_p3_7 | ui behaviour | every depth field shows its reference |
| every_limit_is_drawn_and_named_p5d | egui layout | every chart limit is drawn and named |
| every_object_has_one_eye_e6 | ui behaviour | every object row has one eye |
| every_side_panel_fits_its_width_g_panelfit | egui layout | side panels keep their width |
| every_stage_that_moves_a_number_is_on_the_card_g_visible | ui behaviour | every number-moving stage is on the card |
| export_parity_core_vs_gui_p0 | core rule | core and GUI export agree |
| export_refuses_stale_result_g_stalexport | core rule | edited op never exports old geometry |
| export_refuses_ungenerated_op_g_exportskip | core rule | ungenerated enabled op is named at export |
| export_states_the_feed_stage_w2_5 | core rule | every export states its feed stage |
| feeds_apply_drops_result_n13 | controller rule | feeds Apply drops the cached result |
| feeds_charts_draw_lines_not_shading_g_chartlines | egui layout | feeds charts draw lines, band only if published |
| file_dialogs_run_off_the_frame_f218 | source scan +scan | file dialogs never block the frame |
| folder_maps_name_real_files_f140 | source scan | folder maps name real files |
| freshness_surfaces_g_freshrender | controller rule | freshness surfaces agree on stale state |
| gate_tests_read_no_operator_paths_f155 | source scan | tests read no operator paths |
| generate_all_counts_already_current_w3k | controller rule | generate_all counts already-current operations |
| generate_all_fixpoint_parity | controller rule | GUI and MCP Generate All walk one plan |
| generate_all_skips_disabled_g_genalldisabled | controller rule | Generate All submits only enabled ops |
| get_notifications_g_toastread | controller rule | toasts readable by MCP without consuming |
| hatches_are_not_named_in_viz_wp7 | source scan | viz names no session mutation hatch |
| height_diagram_drag_prefers_bottom_and_rounds_r5 | egui layout | height diagram drag prefers bottom, rounds value |
| inspector_header_wraps_g_reachwrap | egui layout | inspector header sentences wrap |
| inspector_width_is_tab_independent_up4 | egui layout | inspector width equal on every tab |
| keyed_pin_panel_reads_the_real_strips_g_pinpanel | ui behaviour | pin auto-place reads real clear strips |
| load_requests_only_25d_regen_g_loadregen | controller rule | project load regenerates 2.5D ops only |
| loose_executor_is_not_named_in_viz_wp12 | source scan | viz names no loose executor |
| mcp_authoring_surface | controller rule | MCP authors a job from scratch |
| mcp_core_arm_describes_every_row | controller rule | every MCP mutation goes through Core arm |
| mcp_escape_hatches | controller rule | MCP escape tools answer during generation |
| mcp_export_names_a_safety_finding_edg06 | controller rule | MCP export names a safety finding |
| mcp_rebind_surface_g_mcprebind | controller rule | MCP can rebind tool and model |
| mcp_toasts_report_outcome_g_mcptoast | controller rule | MCP toast reports outcome, not request |
| mcp_wire_surface_pin | controller rule | MCP wire surface matches snapshot |
| model_refresh_carries_targets_g_reloadtargets | controller rule | model refresh keeps drill targets |
| model_refresh_invalidates_results_g_rescalestale | controller rule | model refresh drops old results |
| modulated_feeds_reach_gcode_g_modexport | core rule | emitted G-code carries modulated feeds |
| new_3d_op_boundary_is_silhouette_plus_tool_r2 | core rule | new 3D op boundary: silhouette plus tool |
| new_and_save_as_keep_the_guard_s3 | ui behaviour | New and Save As keep unsaved guard |
| no_limit_reads_the_op_type_p29_last | source scan | no limit reads the op type |
| no_surface_matches_a_limit_p29_10 | source scan | no surface matches a limit or state enum |
| non_egui_sites_write_through_commands_wp6b | source scan | non-egui sites write through commands |
| now_playing_names_the_move_s7 | ui behaviour | "Now playing" names the current move |
| one_apply_feeds_funnel_for_every_surface_f114 | core rule | one Apply-Suggest funnel for all surfaces |
| one_bounded_response_vocabulary_cli04 | controller rule | MCP reads share bounded-response words |
| one_depth_caution_g_depthstockgui | core rule | one depth caution, no GUI copy |
| one_draft_for_every_add_door_s11 | controller rule | one draft door for GUI, MCP, CLI |
| one_drill_family_predicate_f095 | source scan | GUI does not re-derive drill family |
| one_height_order_rule_for_every_surface_f033 | core rule | one height-order rule on every surface |
| one_place_per_diagnostic_w2b | controller rule | one place per diagnostic, one state word |
| one_start_from_row_g_startfrom | ui behaviour | one rest path; draw never writes |
| one_verdict_on_every_surface_s1c | controller rule | one verdict on every GUI surface |
| open_guard_asks_before_discarding_g_openguard | ui behaviour | unsaved project is never replaced silently |
| open_refuses_unsupported_project_g_nolegacy | controller rule | unsupported project refusal reaches the operator |
| operations_registry_ui05 | source scan | each operation has one UI row |
| overlays_registry | ui behaviour | one overlay registry feeds panel and MCP |
| p17_visual_snapshots | render | envelope section image snapshots at two widths |
| p29_10_explainer_field_instrument | source scan | instrument: writes force-field grids for explainer |
| panel_drafts_leave_egui_memory_ui09 | source scan +scan | panel drafts live in state, parsed once |
| panels_read_the_token_module_up1 | source scan | token module complete; literal budget only falls |
| pick_mode_picks_by_kind_p4_5 | ui behaviour | pick mode filters kinds, hover, right-click layer |
| pin_editor_and_viewport_p7 | ui behaviour | pin wizard edits, viewport pin overlays |
| pin_section_fixes_in_place_r2 | ui behaviour | pin block: one status, warning, button |
| pin_wizard_apply_cancel_r4 | ui behaviour | pin wizard apply and cancel contract |
| production_writes_go_through_apply_wp15a | source scan | no production write bypasses apply |
| profile_through_cut_line_g_throughcut | ui behaviour | profile through cut names holding |
| rail_row_menus_stage2 | ui behaviour | every rail row has one row menu |
| reach_overlay_p5 | render | reach overlay colours on the model mesh |
| readiness_shows_the_limits_g_readylimits | ui behaviour | Readiness page shows each safety limit |
| render_pipelines_headless_g_pipesmoke | render | every viewport pipeline builds on device |
| ribbon_and_mcp_diagnostic_ids_n4 | controller rule | inspector and MCP report same diagnostic ids |
| set_dressup_field_names_every_owner_f016 | source scan | MCP description names every owner key |
| setup_deletion_routes_wp28 | source scan | one setup-deletion route with confirmation |
| setup_header_lists_the_dowels_p10 | core rule | G-code header and sheet list dowels |
| show_me_frames_the_items_p4_4 | ui behaviour | "Show me" frames items and lost picks |
| side_on_greys_in_control_p6_7 | ui behaviour | Side "On the line" greys In Control |
| stale_set_has_one_answer_in_viz_wp28 | source scan | viz names no second staleness model |
| stock_panel_edit_clears_auto_from_model_r12 | ui behaviour | stock edit clears auto-from-model |
| tabular_data_reads_one_table_ic2 | egui layout | tabular data uses one table, Details |
| the_add_menu_offers_what_one_model_serves_m10 | ui behaviour | add menu offers ops one model serves |
| the_bottom_height_row_is_on_the_heights_tab_d6 | ui behaviour | Heights tab shows the Bottom row |
| the_card_names_every_entry_rule_g10 | ui behaviour | Feeds card names plunge and entry rules |
| the_card_shows_one_planned_row_and_a_drawer_p29_10 | ui behaviour | card shows one limit row and drawer |
| the_card_states_the_width_assumptions_p13c | ui behaviour | card states computed width assumptions |
| the_chart_kit_draws_the_envelope_p17 | egui layout | chart kit draws the envelope plot |
| the_charts_are_one_drawer_f09 | ui behaviour | daily fields first, charts in drawer |
| the_chipload_verdict_is_one_row_g_chipverdict | ui behaviour | chipload verdict row places cut or abstains |
| the_corridor_bounds_the_band_g_corridor | ui behaviour | nomogram draws only bounds it has |
| the_default_mesh_profile_is_one_config_ra | core rule | default mesh Profile config is one |
| the_dock_states_read_live_state_g_vpstate | ui behaviour | viewport dock reads live state |
| the_dot_becomes_a_ring_in_flight_g_ring | egui layout | busy row draws moving ring, idle dot |
| the_drag_anchor_is_the_surface_point_c3a | ui behaviour | orbit pivot comes from surface under press |
| the_envelope_hover_abstains_outside_k2b | ui behaviour | envelope hover abstains outside envelope |
| the_envelope_plot_marks_the_operator_and_the_proposal_k2b | ui behaviour | envelope plot marks operator and proposal |
| the_envelope_plot_shows_only_what_limits_the_cut_p5c | ui behaviour | envelope plot shows only what limits |
| the_feeds_lock_holds_one_field_w3k | ui behaviour | feeds lock holds one of three values |
| the_feeds_memo_fills_on_every_tab_w3i | ui behaviour | feeds memo fills on every tab |
| the_feeds_modal_holds_one_scope_dc5a | ui behaviour | feeds modal holds one scope in state |
| the_geometry_rows_fit_the_inspector_f22 | egui layout | geometry rows fit the inspector column |
| the_gui_can_set_a_feed_g_fscontrol | ui behaviour | operator can set feed, plunge, RPM |
| the_gui_load_says_the_pin_keying_fact_once_p9 | ui behaviour | GUI load says pin-keying fact once |
| the_gui_reads_the_session_suggest_door_p29_9 | source scan +scan | GUI feeds doors read session Suggest |
| the_gui_run_book_reads_the_view_checkpoints_runbook | core rule | run book reads view checkpoints |
| the_head_and_shoe_rows_fit_the_rail_h2 | egui layout | head and shoe rows fit rail |
| the_heights_diagram_fits_f2 | egui layout | heights diagram draws model and fits |
| the_help_key_is_the_param_name_ui04 | source scan +scan | tooltip keyed on parameter name |
| the_hole_rows_show_each_fit_p6_7 | ui behaviour | hole rows show each fit |
| the_inspector_bad_states_w0 | egui layout | inspector bad states measured before tidy |
| the_inspector_draws_only_kit_rows_w6 | egui layout +scan | inspector draws only kit rows |
| the_inspector_nests_once_dc5 | egui layout +scan | toolpath inspector nests once |
| the_inspector_text_is_bounded_ic1 | egui layout | inspector shows fields, not paragraphs |
| the_issue_stack_is_capped_w6 | ui behaviour | issue stack capped; blockers always shown |
| the_junction_row_writes_the_old_value_p6b | ui behaviour | junction deviation row writes typed value |
| the_k5_rule_rows_reach_every_surface_k5 | core rule | physical rule rows reach every surface |
| the_limit_rows_read_their_own_bound_g_ownbound | ui behaviour | each limit row reads its gate's bound |
| the_lineage_is_one_closed_details_k8 | ui behaviour | lineage is one closed Details |
| the_machine_list_is_one_list_s4 | ui behaviour | Machine panel has one machine list |
| the_machine_panel_names_the_rigidity_class_p11c | ui behaviour | Machine panel names rigidity class |
| the_mcp_horizontal_flag_reads_the_core_constant_l8 | controller rule | MCP horizontal flag reads core constant |
| the_menus_read_one_action_table_s3 | ui behaviour | menus read one action table |
| the_mouse_scheme_is_one_table_cam8 | ui behaviour | mouse scheme is one table |
| the_nomogram_readout_abstains_g_hoverbound | ui behaviour | nomogram readout reports pointer or nothing |
| the_obstacle_form_adds_on_apply_only_m10 | ui behaviour | obstacle form adds only on Apply |
| the_orbit_keeps_its_pivot_on_its_pixel_cam1 | ui behaviour | orbit keeps pivot on its pixel |
| the_pan_keeps_the_point_under_the_cursor_cam3 | ui behaviour | pan keeps point under cursor |
| the_panel_feeds_run_once_per_input_f216 | ui behaviour | feeds calculator runs once per input |
| the_picker_has_five_groups_and_fits_700_s3 | egui layout | add-op picker: five groups, fits 700 |
| the_pocket_open_paths_row_p6_7 | ui behaviour | Pocket open paths row and marks |
| the_pocket_open_sides_row_opensides | ui behaviour | Pocket "cut past open sides" row |
| the_power_row_names_its_force_line_b6 | ui behaviour | power row names its force line |
| the_rationale_prints_the_feed_with_the_rpm_p23b | controller rule | rationale prints feed with RPM |
| the_recommendation_explains_each_row_g_whyrow | ui behaviour | each recommended number explains itself |
| the_recommended_column_is_what_apply_writes_g_recomapplied | ui behaviour | recommended column equals what Apply writes |
| the_selection_colours_live_in_colors_p4_4 | source scan +scan | selection colours in one file, one upload |
| the_selection_section_writes_edits_only_p4_3 | ui behaviour | Selection section sends edits only |
| the_setup_lists_are_kit_rows_p6 | ui behaviour | setup panel lists are kit rows |
| the_setup_rail_is_one_weight_dc4 | source scan | Setup rail draws one weight |
| the_setup_rail_rows_are_one_shape_s4 | ui behaviour | Setup rail rows: one shape, click selects |
| the_shortcut_window_scrolls_and_lists_each_key_once_s3 | ui behaviour | shortcuts window lists each key once |
| the_sim_chart_seeks_on_a_dot_p17 | ui behaviour | sim chart dot seeks to move |
| the_sim_inspector_is_tabbed_ic3 | ui behaviour | Sim inspector tabs, opens on charts |
| the_sim_row_offers_its_visibility_control_ur3 | source scan | sim operation row offers visibility control |
| the_simulation_page_is_summary_first_dc6 | ui behaviour | Simulation page is summary first |
| the_speeds_apply_holds_the_cut_g_speedsonly | core rule | "Match vendor chipload" holds the cut |
| the_state_layer_imports_no_interaction_f3 | source scan | state layer imports no interaction |
| the_step_records_reach_every_surface_p13b | controller rule | step records identical on GUI, MCP, CLI |
| the_tab_editor_writes_one_step_per_act_p4_6 | ui behaviour | hand-tab editor writes one step per act |
| the_template_has_one_door_s7_8 | controller rule | one door for geodesic template |
| the_tool_diameter_row_writes_the_old_value_p6c | ui behaviour | tool diameter row writes typed value |
| the_tool_refusal_shows_with_no_hover_p6c | ui behaviour | tool refusal shows without hover |
| the_tool_saves_to_a_catalog_list_s4 | ui behaviour | tool saves to a catalog list |
| the_toolpath_card_is_five_elements_dc1 | egui layout | toolpath card is five elements |
| the_view_cube_faces_map_to_the_six_presets_cam10 | ui behaviour | view cube faces map to six presets |
| the_viewport_dock_reaches_every_option_g_vpdock | ui behaviour | viewport dock reaches every option once |
| the_viewport_picks_once_per_frame_b1 | source scan | one hover pick per frame |
| the_warnings_tab_reads_every_triage_class_f189 | ui behaviour | Warnings tab reads every triage class |
| the_wheel_belongs_to_the_top_layer_g_scrolllayer | ui behaviour | wheel drives the top layer only |
| the_work_is_framed_in_the_free_area_e6 | ui behaviour | work framed in free viewport area |
| the_workspace_bar_is_a_strip_dc3 | egui layout +scan | workspace bar is a strip with indicators |
| the_zoom_keeps_the_point_under_the_cursor_cam2 | ui behaviour | wheel zooms toward the cursor |
| translucent_stock_and_reach_draw_order_r7 | render | translucent stock and reach draw order |
| ui_string_hygiene | source scan | no baked indentation in visible strings |
| viewport_draws_selected_only_wp27 | ui behaviour | viewport draws selected toolpath by default |
| warnings_do_not_cover_the_tabs_dc7 | egui layout | load warnings never cover workspace tabs |
| wizard_e2e | controller rule | export wizard end to end |
| workspace_menu_complete_g_wsmenu | ui behaviour | every workspace is reachable from menu |

## Not covered

- `ui/components/glyph_tests.rs`, `ui/automation/tests.rs`, `app/synthetic_input/tests.rs`: header doc and test names only.
- `ui/components/mod.rs`: module list and conventions only.
- Test files: header doc and assert scan; not every line of each body.
- Subfolders of `tests/` (`envelope_k2b`, `fixtures`, `inspector_bad_states`, `inspector_harness_p6_7`, `limits_fixture`, `snapshots`): not in this area.
- `DESIGN_SPEC.md`: rule sections only; sections 3 and 6 not line by line.
- No build or test run; no GUI run.
