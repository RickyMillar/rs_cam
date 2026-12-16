# GUI fix plan Stage 5 P6c: report

Base: `efa9d4cdf`. Spec: `STAGE5_P6_DESIGN.md` §2.1 to §2.4, §2.6, §3 (P6c),
§4.2 to §4.4, §6, rulings L19 to L23. The implementer made no commit.

## What changed, per file

| File | Change |
|---|---|
| `src/ui/components/number.rs` | New dial `NumberSpec::length_units(SizeUnits)`. New `pub(super) fn length_entry(drag, units)`: the one length entry rule. It sets the parser `size_units::parse_length_entry` in both units. It sets the formatter `size_units::entry_text` in inches only. `number_field` reads the dial. `optional_number_field` has a `debug_assert!` that the dial is off. New unit test `a_length_units_spec_prints_the_entry_text_p6c`. |
| `src/ui/components/value_row.rs` | The length branch calls `super::number::length_entry`. The metric branch keeps `.suffix`. The unused `size_units` import goes. |
| `src/ui/properties/tool.rs` | Kit-only (table below). "Save to library" is not changed. |
| `src/ui/properties/model_sim_panels.rs` | Kit-only (table below). Sim state and playback logic are not changed. |
| `src/ui/toolpath_row_controls.rs` | New `pub const WIDTH` (eye + C + R + two gaps = 22 + 36 + 8 = 66). New private `GLYPH_BUTTON` (18 x 16): both `.min_size` calls and `WIDTH` read it. |
| `tests/component_contracts_up2.rs` | The `ui/properties/tool.rs` row of `RAW_DRAG_VALUE_ALLOWANCE` goes. A comment states why. |
| `tests/the_inspector_draws_only_kit_rows_w6.rs` | `FILES` gets `("tool.rs", "fn draw_save_to_library")` and `("model_sim_panels.rs", "fn draw_simulation_panel")`. The doc says that the panel of every selection is in the scan. `RAW_ALLOWED` stays empty. |
| NEW `tests/the_tool_diameter_row_writes_the_old_value_p6c.rs` | The equivalence test (table below), and a test that an inch row paints `1/4"`. |
| NEW `tests/the_tool_refusal_shows_with_no_hover_p6c.rs` | A draft with `helix_deg = 95` paints "Cannot apply: …", "● Not applied", "Apply" and "Revert" with no pointer input. |
| NEW `tests/the_sim_boundary_row_is_an_item_row_p6c.rs` | Simulation results with boundaries 7 and 3, at 240 and 340 points: each row is a `Row` record with the name as label, the eye is inside its row, the order stays, the tool name and "Jump to start" paint, the content fits, and a click on eye 3 sends `ToggleToolpathVisibility(3)`. |

## Converted sites (old → kit call)

`tool.rs`:

| Site | Old | New |
|---|---|---|
| Tool label line | `ui.label(RichText … TEXT_FAINT)` | `OneLine::new(tool.label()).color(TEXT_FAINT)` |
| Refusal | `ui.label("Cannot apply: {e}")` in `theme::ERROR` | `Banner::new(Role::Danger, text)` (L19). The same text is the `disabled_reason` of Apply. |
| Mark, Apply, Revert | `ui.horizontal` with a small WARNING label and two raw buttons | `ButtonRow::new().lead("● Not applied", tokens::CAUTION)`, `Button::primary("Apply")` (`.enabled(refusal.is_none())`, `.disabled_reason(text)`), `Button::quiet("Revert")`. Hovers are the old text. |
| Caution line | `ui.label` in WARNING | `OneLine::new("{GLYPH_CAUTION} {caution}").color(tokens::CAUTION)`; the hover gives the full text when it truncates. |
| "Cutter geometry" | `ui.label(strong)` | `SectionHeader::new("Cutter geometry")` |
| "Cross-Section Preview" | `ui.label(strong)` | `SectionHeader::new("Cross-Section Preview")` |
| Diameter | raw `DragValue` with a custom parser and formatter | `PropRow::new(label).unit(unit).number(.., &NumberSpec::new(0.1).range(range).keep_out_of_range().length_units(units))` |

`model_sim_panels.rs`:

| Site | Old | New |
|---|---|---|
| Close open shapes | `ui.horizontal` with two raw buttons | `ButtonRow` with `Button::quiet(..).enabled(shape.can_close_with_line / can_move_ends_together)`; the same hovers. |
| Sim toolpath row | `ui.horizontal` dot + name + tool name labels, then an indented row of controls | `ItemRow::new("inspector.simulation.toolpaths.<raw>", name).lead(Lead::Dot(color)).selected(is_current).summary(tool_name).menu_room(false).trailing_ui(toolpath_row_controls::WIDTH, draw)` (L22) |
| "Jump to start" | `ui.horizontal` + `small_button` | `Button::quiet("Jump to start")`; the click sets `current_move = boundary_start` and `playing = false` as before. |

## Diameter equivalence (SAFETY)

The test drives the real Tool panel and the old raw field side by side from
6.0 mm. It compares the stored `f64` bits. Every input below gives equal
bits on both sides. No input gives a different stored value.

| Units | Input | Stored (mm) | Painted |
|---|---|---|---|
| Metric | Drag 7 | 6.3 | 6.3 |
| Metric | Drag 23 | 8.3 | |
| Metric | Drag -11 | 5.5 | |
| Metric | Type "6.35" | 6.35 | |
| Metric | Type "8" | 8.0 | 8.0 |
| Metric | Type "1/4" | 0.25 | |
| Metric | Type `1/4"` | 6.35 | |
| Metric | Type "0.25in" | 6.35 | |
| Metric | Type "12mm" | 12.0 | |
| Metric | Type "500" | 100.0 (clamp) | |
| Metric | Type "abc" | 6.0 (no change) | |
| Metric | Type "-3" | 6.0 (no change) | |
| Imperial | Drag 7 | 6.3 | `0.248"` |
| Imperial | Drag -11 | 5.5 | `0.217"` |
| Imperial | Type "1/4" | 6.35 | `1/4"` |
| Imperial | Type "0.25" | 6.35 | `1/4"` |
| Imperial | Type "1-1/4" | 31.75 | `1-1/4"` |
| Imperial | Type "1 1/4" | 31.75 | |
| Imperial | Type `3/8"` | 9.524999999999999 | `3/8"` |
| Imperial | Type "6mm" | 6.0 | `0.236"` |
| Imperial | Type "5in" | 100.0 (clamp) | `3-15/16"` |
| Imperial | Type "abc" | 6.0 (no change) | `0.236"` |

Non-vacuity: the test asserts that exactly four inputs leave the value
unmoved (Metric "abc", Metric "-3", Imperial "6mm", Imperial "abc").

## Injections

| Injection | Red line |
|---|---|
| Raw `egui::DragValue::new(&mut tool.diameter)` in `tool.rs` | up2 `a_labelled_numeric_row_is_the_kit_element_ui10`: "Over budget: ui/properties/tool.rs 1 (allowed 0)"; w6: "tool.rs: `DragValue::new(` 1 times" |
| Raw `ui.label("p6c injection");` in `model_sim_panels.rs` | w6: "model_sim_panels.rs: `ui.label(` 1 times" |
| No imperial formatter in `length_entry` | `the_diameter_row_stores_what_the_old_field_stored_p6c`: "Imperial Drag(7.0): the kit row does not paint "0.248\""; `an_inch_row_paints_the_inch_text_p6c`: `"1/4\"" not in [...]` |
| No Danger `Banner` in `tool.rs` | `a_refused_draft_paints_its_reason_with_no_hover_p6c`: "the Tool panel does not paint "Cannot apply: tool helix_deg = 95: must be < 90" with no hover" |

The implementer restored each file with `command cp -f` and checked it with `cmp`.

## Gates

23 integration binaries in one run (`-j 2 --no-fail-fast -- --test-threads 2`),
all `ok`: w6 3, up2 27, s4 1, ic1 8 (86.54s), f218 6, wp27 3, e6 36, ui04,
f140, up1, ui_string_hygiene, dc6, ic3, command_surface_completeness,
mcp_wire_surface_pin, overlays_registry 13,
feeds_charts_draw_lines_not_shading_g_chartlines,
generate_all_skips_disabled_g_genalldisabled, apply_contract_a3,
the three new p6c tests (2, 1, 1), the_setup_lists_are_kit_rows_p6. The 23
`test result:` lines, in log order:

```
ok. 16 passed   ok. 17 passed   ok. 27 passed   ok. 6 passed    ok. 4 passed
ok. 3 passed    ok. 4 passed    ok. 2 passed    ok. 2 passed    ok. 36 passed
ok. 10 passed   ok. 5 passed    ok. 3 passed    ok. 8 passed    ok. 1 passed
ok. 1 passed    ok. 6 passed    ok. 8 passed    ok. 2 passed    ok. 1 passed
ok. 5 passed    ok. 2 passed    ok. 13 passed   (each: 0 failed)
```

- `--lib -- --test-threads 2`: `test result: ok. 769 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 68.43s`
- `clippy -q -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`: exit 0, no output.
- `rustfmt --edition 2024 --check`: clean on all ten files.

IC1: `the_inspector_text_is_bounded_ic1` holds its caps (Tool 17, Model 2D
4, Model 3D 11). No IC1 fixture holds a tool refusal; the refusal Banner is
DANGER, so its wrap is allowed.

## Automation ids

- New: `inspector.simulation.toolpaths.<raw>` (a `Row`; the label is the
  toolpath name).
- Kept: `inspector.simulation.toolpaths.<raw>.eye` (the same id, now inside
  the row rect). Each C and R click target stays.
- Kept: the diameter field (the `PropRow` label "Diameter Ø" / "Tip Ø").
- Gone: none. `ButtonRow`, `Button`, `Banner`, `SectionHeader` and `OneLine`
  record no id.

## Visible changes (breaks)

- Tool Apply is a primary button. "● Not applied" paints at body size in
  CAUTION; before, it was small in `theme::WARNING` (the same colour).
- The tool refusal is a Danger `Banner` (bold, with the role glyph) and the
  `disabled_reason` of Apply. Before, it was a plain ERROR label.
- The tool label line and the caution line are caption-size `OneLine`s.
  They truncate, and the hover gives the full text.
- "Cutter geometry" and "Cross-Section Preview" are section headers.
- A Simulation toolpath row is one `ItemRow`. The current toolpath has the
  selected fill; before, it had a WHITE bold name. The tool name is the
  summary line; the eye, C and R sit at the row end, not on a second line.
- "Jump to start" is a quiet kit button, not a small button.
- The two close buttons of the model panel wrap when the panel is narrow.

## Deviations

- `toolpath_row_controls.rs` got a private `GLYPH_BUTTON` constant as well
  as `WIDTH`. Reason: `WIDTH` derives from the button size, so the size has
  one owner.
- `optional_number_field` has a `debug_assert!` that `length_units` is off,
  because it does not read the dial.
- The advisor tool is not available in this session (as in P6a and P6b).
  The implementer made no advisor call.
- `components/CLAUDE.md` (3984 bytes) and `ui/properties/CLAUDE.md` (3979
  bytes) are not changed. Their rules already cover P6c.

## Open points

- The w6 scan does not read `properties/mod.rs` (one raw `ui.label` in
  `draw_nothing_selected`), `getting_started.rs` (one `ui.horizontal`),
  `lineage.rs`, `map_row.rs`, `panel_apply.rs`, `pills.rs` and `tests.rs`.
  The w6 doc says so.
- The Tool panel paints "Apply" and "Revert" twice in the shape list. The
  P6c tests read with `contains`, so this has no effect on them. The lead can
  check whether the kit `Button` paints a second text shape.
- Screenshots of the Tool and Simulation panels are for the lead.

## Lead closure (2026-12-17)

- Reviewed by path: the diameter row, the shared `length_entry`, the
  refusal `Banner`, the `ButtonRow` of Apply and Revert, the two
  "close open shapes" buttons, the Simulation rows.
- Lead gates: 127 viz test files green (the source-scan files and the
  P6c files); viz `--lib` 769 passed; `rs_cam_mcp` 43 passed; clippy
  clean; release build.
- Captures (release build, dome fixture, 1400 x 700):
  `s5_p6c_tool_panel.png` (the Tool panel, kit rows) and
  `s5_p6c_tool_draft.png` (a draft edit: "● Not applied", the primary
  "Apply", the quiet "Revert"). The lead clicked "Revert"; the project
  took no edit (`load_project` was not refused).
- Not captured: the refusal banner. The live fields clamp or refuse each
  bad entry that the lead typed (corner radius 9 gives 3.00; diameter 0
  is not accepted), so the refusal state did not show in the live GUI.
  The test `the_tool_refusal_shows_with_no_hover_p6c` holds it.
- "Apply painted twice" is no defect: the kit `Button` paints one
  transparent native label for the layout and one visible label.
- FOUND BY THE LEAD: `draw_simulation_panel` is dead code in the app.
  `properties::draw` calls it only in the Simulation workspace, and
  `draw_simulation_layout` (app.rs) does not call `properties::draw`; it
  draws `sim_op_list` and `sim_diagnostics`. `get_ui_widgets` with the
  prefix `inspector.simulation` gives no widget after a run. The module
  `toolpath_row_controls.rs` has no other caller. P6c converted this code
  and it is committed as built (kit-only, green). Its deletion is a
  Stage 7 part (ruling S7-L9), because `viewport_draws_selected_only_wp27`
  and `overlays_registry` read its source. The L22 point "the layout of
  the Simulation boundary row" needs no operator view.
- Open, from the agent: the w6 scan does not read `properties/mod.rs`
  (one raw label) or `getting_started.rs` (one raw `ui.horizontal`).
