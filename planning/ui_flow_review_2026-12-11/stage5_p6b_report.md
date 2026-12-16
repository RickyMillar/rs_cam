# Stage 5 P6b report: the machine panel and the head section are kit-only

Spec: `STAGE5_P6_DESIGN.md` §2.2, §2.3 (`max_decimals`), §2.4 (machine_panel.rs,
head.rs), §2.5, §3 P6b, §4.2-4.4, §6, rulings L19-L23.

## 1. The GRBL `$$` preview: the facts of today (written before the edit)

Source: `machine_panel.rs` `draw_grbl_import`, HEAD `a02c1666e`, lines 495-672.

| # | Fact | Look | Hover |
|---|---|---|---|
| F1 | header "Will apply:" | small strong | none |
| F2 | "• Accel X/Y/Z = {:.0}/{:.0}/{:.0} mm/s²" | small | none |
| F3 | "• Junction dev ($11) = {jd:.3} mm" | small | none |
| F4 | "• Max rate X/Y/Z = {:.0}/{:.0}/{:.0} mm/min" | small | none |
| F5 | "• Max Feed: {current:.0} → {new:.0} mm/min" | small | none |
| F6 | "• Arc tol ($12) = {at:.3} mm (advisory)" | small weak | none |
| F7 | "• Controller: grblHAL (post dialect follows)", only for grblHAL | small | H1 |
| F8 | "• S range ($31/$30) = {lo:.0}..{hi:.0}", when `rpm_range()` is Some | small | H2 |
| F9 | else, when `rpm_max` is Some: "• $30 = {hi:.0} (info only)" | small weak | H3 |
| F10 | "• Tool change ($341) = {mode}" | small | H4, only when `ignores_m6()` |
| F11 | "• Spindle delay ($394) = {d:.1} s" | small | none |
| F12 | "• Mist output: yes/no" | small | none |
| F13 | "({n} unrelated $ settings ignored)", when n > 0 | small weak | none |
| F14 | "No GRBL settings recognised in this text." (not recognised) | small DANGER | none |
| F15 | the status line `state.panels.grbl.status` (2 places) | small weak | none |
| F16 | buttons "Load from file…", "Clear", "Apply import"; the paste hint | default | none |

The hovers, exact:

- H1: "The text names grblHAL (the welcome line or $I). The project exports with the grblHAL post."
- H2: "The export clamps every S word into this range, with a warning."
- H3: "$30/$31 are the PWM spindle range. A spindle plugin (VFD) can override them. $I shows a spindle plugin, or no $I was pasted, so the export does not clamp S to them."
- H4 (the L22 text source): "$341=4: the board ignores M6. A multi-tool file will not stop for the change. The export warns."

## 2. The facts after the change (ticked)

The preview is ONE `DataTable::new("grbl_import")` under a small-caps
`SectionHeader` "Will apply". The lib tests
`the_grbl_preview_paints_every_fact_p6b` and
`the_grbl_preview_paints_the_s_range_and_the_mist_p6b` paint the table in a
340 px right panel, a vertical scroll area and an indent, and assert each
fact. No fact galley elides at 340 px.

| # | New row | Hover | Tick |
|---|---|---|---|
| F1 | `SectionHeader::new("Will apply").small_caps()` (the colon goes: a header) | none | yes |
| F2 | `value("Accel X/Y/Z", "a/b/c").unit("mm/s²")` | none | yes |
| F3 | `value("Junction dev ($11)", "{:.3}").unit("mm")` | none | yes |
| F4 | `value("Max rate X/Y/Z", "a/b/c").unit("mm/min")` | none | yes |
| F5 | `value("Max Feed", "{cur:.0} → {new:.0}").unit("mm/min")` | none | yes |
| F6 | `value("Arc tol ($12)", "{:.3}").unit("mm").status(Info, "advisory")` | none | yes |
| F7 | `value("Controller", "grblHAL (post dialect follows)")`, grblHAL only | H1 (const `GRBLHAL_HOVER`) | yes |
| F8 | `value("S range ($31/$30)", "{lo:.0}..{hi:.0}")`, when `rpm_range()` | H2 (const `S_RANGE_HOVER`) | yes |
| F9 | else `value("$30", "{hi:.0}").status(Info, "info only")` | H3 (const `RPM_INFO_HOVER`) | yes |
| F10 | `value("Tool change ($341)", mode)`; `ignores_m6()` adds `status(Caution, "M6 ignored")` | H4 (const `IGNORES_M6_HOVER`), only when `ignores_m6()` | yes |
| F11 | `value("Spindle delay ($394)", "{:.1}").unit("s")` | none | yes |
| F12 | `value("Mist output", "yes"/"no")` | none | yes |
| F13 | `record("{n} unrelated $ settings ignored")` (the brackets go: a record line) | the record hover (full text) | yes |
| F14 | `OneLine::new("No GRBL settings recognised in this text.").color(tokens::DANGER)` | the full text | yes |
| F15 | `OneLine::new(status)` in both places | the full text | yes |
| F16 | `ButtonRow`: `Button::quiet("Load from file…")`, `Button::quiet("Clear")`; `Button::primary("Apply import")`; the paste hint unchanged | 2 new hovers, see §10 | yes |

The hover texts H1-H4 are byte for byte the old string literals, moved into
four consts. A row with a hover paints `GLYPH_DETAIL` after its name; the
test asserts the mark on Controller, $30, S range and Tool change.
L22: "M6 ignored" paints in `tokens::CAUTION` (asserted).

## 3. Changes per file

- `src/ui/components/number.rs`: `NumberSpec::max_decimals(n)` (field,
  builder, `drag` sets `DragValue::max_decimals`); `decimals` and
  `max_decimals` exclude each other (`debug_assert!`). Unit test
  `a_max_decimals_spec_prints_at_most_that_many_decimals_p6b`.
- `src/ui/properties/machine_panel.rs`: the junction row; `draw_grbl_import`
  on kit doors; the new pure builder `grbl_preview(&GrblImport, f64) ->
  DataTable`; the four hover consts; two lib tests.
- `src/ui/properties/head.rs`: five raw sites on kit doors (§4).
- `tests/component_contracts_up2.rs`: the machine_panel rows of
  `RAW_DRAG_VALUE_ALLOWANCE` and `HAND_ROLLED_EMPHASIS` go (a comment says why).
- `tests/tabular_data_reads_one_table_ic2.rs`: `TABLE_SURFACES` 4 → 5,
  `("ui/properties/machine_panel.rs", 15)`. 15 = the measured count of
  `DataTable::new(` + `DataRow::` in the code: 2 (rigidity) + 13 (preview).
- `tests/the_inspector_draws_only_kit_rows_w6.rs`: FILES gains
  `("machine_panel.rs", "fn draw_grbl_import")`, `("head.rs", "fn draw_shoe")`;
  the doc names P6b. `RAW_ALLOWED` stays empty.
- NEW `tests/the_junction_row_writes_the_old_value_p6b.rs`.

## 4. Converted sites

| File | Old call | Kit call |
|---|---|---|
| machine_panel.rs | `PropRow..numeric().show(.. egui::DragValue::new(..).speed(0.001).range(..).clamp_existing_to_range(false).max_decimals(4))` | `PropRow::number(.., &NumberSpec::new(0.001).range(..).keep_out_of_range().max_decimals(4))` |
| machine_panel.rs | `ui.horizontal` + 2 `ui.button` | `ButtonRow` + 2 `Button::quiet` |
| machine_panel.rs | `ui.label(status .small().weak())` ×2 | `OneLine::new(status)` |
| machine_panel.rs | `ui.label(.. DANGER)` | `OneLine::new(..).color(tokens::DANGER)` |
| machine_panel.rs | `ui.label("Will apply:" .small().strong())` | `SectionHeader::new("Will apply").small_caps()` |
| machine_panel.rs | 12 bullet `ui.label`s | `grbl_preview` `DataTable` |
| machine_panel.rs | `ui.button("Apply import")` | `ui.add(Button::primary("Apply import"))` |
| head.rs | `ui.horizontal_wrapped` + `ui.label("Preset")` + `Button::new` ×2 | `ButtonRow::new().lead("Preset", TEXT_BODY)`, `PRESETS.get(i)` |
| head.rs | `ui.label("Fixed parts, from the holder face up" ..).on_hover_text(FIXED_HOVER)` | `list_line(.., TEXT_MUTED, FIXED_HOVER, &[])` |
| head.rs | `ui.horizontal` + Apply head / Cancel | `ButtonRow`, same hovers |
| head.rs (`draw_shoe`) | `ui.horizontal` + label + right-to-left `Button::quiet("Remove")` | `list_line(.., SHOE_HOVER, &[("Remove", <same hover>)]).clicked == Some(0)` |
| head.rs (`draw_shoe`) | `ui\n.checkbox(&mut limited, "Travel limit").on_hover_text(TRAVEL_HOVER)` | `PropRow::new("Travel limit").hover(Some(TRAVEL_HOVER)).checkbox(ui, &mut limited, "")` |

## 5. Gates

Step gates: step 1 `--lib components::number` 8 passed; step 2 up2 27
passed; step 3 up2 27, ic2 3, f218 3, s4 3, ui09 3; step 4 h2 4; step 5 w6 3.

Final (`--test`, `-j 4 -- --test-threads 2`):

```
the_inspector_draws_only_kit_rows_w6                 ok. 3 passed
component_contracts_up2                              ok. 27 passed
tabular_data_reads_one_table_ic2                     ok. 3 passed
file_dialogs_run_off_the_frame_f218                  ok. 3 passed
the_machine_list_is_one_list_s4                      ok. 3 passed
panel_drafts_leave_egui_memory_ui09                  ok. 3 passed
the_head_and_shoe_rows_fit_the_rail_h2               ok. 4 passed
the_machine_panel_names_the_rigidity_class_p11c      ok. 2 passed
the_inspector_text_is_bounded_ic1                    ok. 8 passed
the_help_key_is_the_param_name_ui04                  ok. 5 passed
folder_maps_name_real_files_f140                     ok. 4 passed
panels_read_the_token_module_up1                     ok. 10 passed
ui_string_hygiene                                    ok. 2 passed
command_surface_completeness                         ok. 17 passed
mcp_wire_surface_pin                                 ok. 2 passed
the_junction_row_writes_the_old_value_p6b (new)      ok. 1 passed
grep list: cycle_time_basis_g_timeest ok. 12; cycle_time_names_its_causes_u3 ok. 4;
  export_parity_core_vs_gui_p0 ok. 3; mcp_authoring_surface ok. 9;
  reach_overlay_p5 ok. 10; the_gui_run_book_reads_the_view_checkpoints_runbook ok. 2;
  wizard_e2e ok. 15
--lib (whole)                                        ok. 768 passed; 0 failed; 2 ignored
--lib a_look_at_the_machine_or_post_panel_is_not_an_edit_s4   ok. 1 passed
clippy -p rs_cam_viz -p rs_cam_mcp --all-targets -D warnings  exit 0, no output
rustfmt --edition 2024 --check (each changed file)   clean
```

The grep also names `face_and_rest_rough.toml` and `mcp_wire_surface.json`:
fixtures, not test targets.

## 6. Injections (each restored with `command cp -f` from the scratchpad; `cmp` clean)

| Injection | Red line |
|---|---|
| `drag.max_decimals(n)` → `let _ = n;` in number.rs | `a_max_decimals_spec_prints_at_most_that_many_decimals_p6b` panicked; `test result: FAILED. 7 passed; 1 failed` |
| `let _ = egui::DragValue::new(&mut jerk_val);` in machine_panel.rs | up2 `a_labelled_numeric_row_is_the_kit_element_ui10`: "Over budget: ui/properties/machine_panel.rs 1 (allowed 0)" |
| delete the Spindle delay and Mist output `row_opt`s | ic2 `derived_data_renders_through_the_one_table_ic2`: "ui/properties/machine_panel.rs holds 13 DataTable / DataRow sites, fewer than 15" |
| `row.status(Role::Caution, "M6 ignored")` → `row` | `the_grbl_preview_paints_every_fact_p6b`: "the preview paints \"M6 ignored\"" ; `FAILED. 1 passed; 1 failed` |

A first try of the ic2 injection (rename `DataRow::value` to an unknown
function) did not compile; the row deletion above is the valid red.

## 7. Junction field: same store

The kit `NumberSpec::drag` builds `DragValue::new(v).speed(0.001)
.range(JunctionDeviation.ui_range()).clamp_existing_to_range(false)
.max_decimals(4)`: the same widget as before. `draw_machine_kinematics`
still writes `kin.junction_deviation_mm = delta` on `changed`, and
`edit.drag(&response)` reads the same `Response`, so the commit through
`flush_machine_snapshot` is unchanged. The new test drags the old raw field
and the new row by +7, +23 and -11 points from 0.020 and asserts the same
`f64` bits (and that the old field moved). The test lives in `tests/`
because a raw `DragValue` in the `machine_panel.rs` test module fails up2
(the scan does not skip `#[cfg(test)]`).

## 8. IC1

`the_inspector_text_is_bounded_ic1` passes at 340 (8 tests). The preview is
inside the closed "Import GRBL $$" disclosure, so the default Machine
panel line count does not change. The lib test asserts no elided galley in
the open preview at 340.

## 9. Automation ids

- Same: the junction field (`PropRow` "Junction dev", scope "machine").
- New: `PropRow` records a Field for "Travel limit" (head section); the old
  `ui.checkbox` recorded none.
- `DataTable`, `ButtonRow`, `Button`, `OneLine`, `list_line` and
  `SectionHeader` record no widget (L16); no id goes away.

## 10. Breaks and visible changes

- "Will apply:" is a small-caps header; the bullets are table rows; "(advisory)"
  and "(info only)" are Info status words; "(n unrelated …)" loses its brackets.
- "Apply import" is a primary kit button; "Load from file…" and "Clear" are
  quiet kit buttons. New hovers: "Read a $$ dump from a text file." and
  "Clear the pasted text and the status line." (`ButtonRow` takes a hover).
- The head captions draw at body size through `list_line` (before: small).
  The "Preset" lead is `TEXT_BODY`. The checkbox "Travel limit" is a
  PropRow: the label is in the label column, the box has no text.
- No machine data, event, command or MCP change. No core edit.

## 11. Deviations

- Max Feed is `DataRow::value("cur → new")`, not `DataRow::change`. The
  change cell splits the value column into 38 % / arrow / 38 % / delta; at
  340 px that is about 58 px for "8000 mm/min" and elides. The value row is
  asserted whole at 340. Not measured with `change` itself.
- head.rs "Travel limit": the design list missed this site (the scanner did
  not match `ui` and `.checkbox(` across a line break). It is converted.
- The fixed-parts caption uses `list_line` too (the design gave `list_line`
  for the shoe caption), so both captions take one door.
- The advisor tool is not available in this session; no advisor call.

## 12. Open points

- No 240 px measure of the open preview (the rail width); the panel is the
  inspector at 340.
- `component_contracts_up2` reads `#[cfg(test)]` code of a src file as product
  code; a test fixture with a raw widget must live in `tests/`.
- CLAUDE.md files: no change (no net text added).

## Lead closure (2026-12-17)

- Reviewed by path: the old bullet list against the new table, line by
  line. Each fact, unit, mark ("advisory", "info only") and hover text of
  the old preview is in the table. The `$341=4` row has the Caution status
  "M6 ignored" (ruling L22) with the old hover.
- Lead gates: 124 viz test files green (the source-scan files and the P6b
  files: the new junction test, ic2, h2, s4, ui09, f218); viz `--lib` 768
  passed; `rs_cam_mcp` 43 passed; clippy clean; release build.
- Capture (release build, dome fixture, 1400 x 700):
  `s5_p6b_grbl_import.png`: the Machine panel, "Import GRBL $$" open, a
  typed `$$` text with `$341=4`. The table "WILL APPLY" shows Accel
  500/500/270 mm/s², Junction dev 0.020 mm, Max rate 8000/8000/1000
  mm/min, Max Feed 4000 → 8000 mm/min, Arc tol with the chip "advisory",
  Tool change ($341) 4 with the Caution chip "M6 ignored", Spindle delay
  2.5 s, "1 unrelated $ settings ignored", then "Apply import". The lead
  clicked "Clear", not "Apply import"; the project took no edit
  (`load_project` was not refused).
- Accepted deviations: Max Feed as one value row; "Travel limit" as a kit
  checkbox row; the head captions at body size.
- Not captured: the head section with a dust shoe (the fixture has an
  unmodelled head); the test `the_head_and_shoe_rows_fit_the_rail_h2`
  holds it. The open preview at 240 wide is not measured.
