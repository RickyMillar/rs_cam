# `ui/components/` — the shared component set

One renderer per repeated UI element (`DESIGN_SPEC.md`).

## Files

- `mod.rs` facade. `section.rs`: `UiExt`, param grids, `SummaryCard`.
- `card.rs`, `notice.rs`: `SectionHeader` (`small_caps`), `Card`, `EmptyState`, `Banner`, `NoticeStack` (`show_issues`: the IssueStack, cap 3, a Danger outranks the cap), `NotMeasured`. `list_box.rs`: `ListBox`. `notes_counter.rs`: `NotesCounter` (0 draws nothing). `data_table.rs`: `DataTable`, `Details` (`show_held`: the caller holds the open state); a clickable row's labels are not selectable.
- `prop_row.rs`: `PropRow`, THE field row (`numeric`, `checkbox`, `state(Role)`, `lock`, `note`, `well_value`; `label_cell_sized` is kit-private). `number.rs`: THE numeric control (`NumberSpec`, `number_field`, `optional_number_field`: unset = empty).
- `kv_row.rs`, `value_row.rs`: COMPAT rows (`KeyValueRow`, `ValueRow`, `OptionalValueRow`); no new caller. `label_cell` is in `prop_row.rs`.
- `drop_down.rs`: `DropDown`, THE combo box (fills the control column; no arrow glyph in a text; `groups`, `filter`). `choice.rs`: `choice::pick` (2-3 values `ChoiceRow`, more a `DropDown`). `row_menu.rs`: `RowMenu`, THE row menu ("…" button and right click, Delete last after a separator), `take_name_focus`.
- `eye.rs`: `eye`, `eye_dim`: THE viewport eye (`EYE_*` tokens).
- `chip.rs`, `pill.rs`: `Role`, `StatusChip`, `CountPill`; `role_of_tone` is THE map from a core `limits::Tone` to a `Role`, `tone_color(tone, ToneSurface)` THE colour of a tone; the only viz matches on a row state.
- `status_line.rs`: `StatusLine`, the inspector header line (meta only beside a whole line). `choice_row.rs`: `ChoiceRow`. `line.rs`: `OneLine`. `panel_title.rs`: `PanelTitle` (one line, no id). `freshness.rs`: staleness.
- `histogram.rs` (the style bar), `sparkline.rs`. `chart.rs`: `PlaneChart`, THE painter-drawn x/y chart (no `egui_plot`; `Axis`, `ChartLine`, `Mark`, `ChartMap`, `nice_steps`); `chart/labels.rs`: the label kit (`place_labels`, `LabelAnchor::LineEnd`, `LabelGround::Ground`). A kit module imports nothing from `ui/feeds`.
- `provenance.rs`, `precedence.rs`: `ProvKind`, `ProvenanceBadge`, `PrecedenceField`. `suggest.rs`, `compare.rs`: Suggest and the deltas.
- `tab_strip.rs`: `TabStrip`, ONE row always (overflow to a `»` menu; a dot adds no width). `glyph_tests.rs`: each non-ASCII literal under `ui/` is in the loaded fonts. `focus_ring.rs`, `format.rs`, `button.rs`, `motion.rs`, `text.rs`.

## The rule: tabular data uses DataTable; derivation goes in Details

- Derived data is rows of `DataTable`: name, value and unit, status (`Role`), source (`ProvKind` or a setting). One line per row; no cell wraps; the hover explains.
- A recommendation row shows only when it differs at the printed precision.
- Default view: the set values, the differences, one status row (`DataRow::note`) per problem. Derivation and provenance go in ONE closed `Details` per section. A chart sits above its table.
- A value not measured reads "N/A", no chip; the reason is on hover.
- Units: mm 2 decimals (coordinates 3), mm/tooth 4, mm/min and RPM 0, % 0-1.

## Invariants

- One renderer per element; it reads `ui/tokens.rs`. Staleness has one cue, `Freshness`; provenance one vocabulary, `ProvKind`.
- A long-job button reports through `Button::progress`. A disabled `Button` takes `Variant::disabled_fill`/`disabled_text`; `disabled_reason` is its hover.

## Sentries (`cargo test -p rs_cam_viz -q --test <name>`)

`component_contracts_up2`, `chrome_reads_the_kit_up3`, `panels_read_the_token_module_up1`, `tabular_data_reads_one_table_ic2`, `the_sim_inspector_is_tabbed_ic3`, `the_toolpath_card_is_five_elements_dc1`, `cut_metric_cards_read_the_gate_g_cutcards`, `the_issue_stack_is_capped_w6`, `inspector_header_wraps_g_reachwrap`, `the_inspector_draws_only_kit_rows_w6`. `--lib`: `components`, `every_painted_glyph_is_in_the_loaded_fonts`.

History: `planning/folder_notes/rs_cam_viz__ui_components.md`.
