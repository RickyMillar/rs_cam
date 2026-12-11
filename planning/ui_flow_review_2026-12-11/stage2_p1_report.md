# Stage 2 P1 report: the kit (DropDown, choice::pick, RowMenu)

Date: 2026-12-12. Design: `STAGE2_DESIGN.md` §2.1-2.4, §2.8, §3 step 1, §4. Lead rulings R-A to R-D accepted; `RowMenu` omits an item that has no command.

P1 moves no call site. P2, P3 and P4 do that.

## Public API

### `components/drop_down.rs` (new, 319 lines)

```rust
pub fn has_arrow_glyph(text: &str) -> bool;              // ▼ ▾ ▶ ▸
pub struct DropDownResponse<R> { pub inner: Option<R>, pub changed: bool,
    pub response: egui::Response, pub rects: Option<RowRects> }
impl<'a> DropDown<'a> {
    pub fn new(id_salt: &'a str, selected: &'a str) -> Self; // debug_assert: no arrow glyph
    pub fn label(self, label: &'a str) -> Self;      // record label outside a row
    pub fn automation(self, local: &'a str) -> Self; // record id local (default: id_salt)
    pub fn filter(self, id: impl Hash + Debug) -> Self; // a type-to-filter field at the top
    pub fn in_row(self, row: PropRow<'a>) -> Self;   // draw in the PropRow control cell
    pub fn items<T: PartialEq + Copy>(self, ui, value: &mut T, options: &[(T, &str)]) -> DropDownResponse<()>;
    pub fn groups<T: PartialEq + Copy>(self, ui, value: &mut T, groups: &[(&str, &[(T, &str)])]) -> DropDownResponse<()>;
    pub fn show_ui<R>(self, ui, add_contents: impl FnOnce(&mut Ui) -> R) -> DropDownResponse<R>;
}
```

Example:

```rust
let changed = DropDown::new("pattern", pattern.label())
    .in_row(PropRow::new("Pattern").explain(EXPLAIN))
    .items(ui, &mut pattern, &PATTERN_OPTIONS)
    .changed;
```

The box width is `ui.available_width()` (the whole control column). The popup height is `content_rect.height() - 2 * tokens::SPACE_7`, at least `tokens::ROW_ACTION`. The text truncates; the hover gives the whole selected text (plus the row hover in a row). egui paints the one arrow.

### `components/choice.rs` (new, 43 lines)

```rust
pub const SEGMENTED_MAX: usize = 3;
pub fn pick<T: PartialEq + Copy>(ui, row: PropRow<'_>, id_salt: &str,
    value: &mut T, options: &[(T, &str)]) -> bool; // true when the value changed
```

Example: `if choice::pick(ui, PropRow::new("Direction"), "direction", &mut dir, &DIRS) { events.push(..) }`.

2-3 options draw a `ChoiceRow`; 4 or more draw a `DropDown` in the row.

### `components/row_menu.rs` (new, 335 lines)

```rust
pub const ELLIPSIS: &str = "\u{2026}";
impl<'a> Item<'a> {
    pub fn new(label, door: AppEvent) -> Self;
    pub fn toggle(label, on: bool, door: AppEvent) -> Self;
    pub fn submenu(label, items: Vec<Item<'a>>) -> Self; // draws only with a drawable item
    pub fn enabled(self, bool) -> Self;
    pub fn hover(self, text) -> Self;
}
impl<'a> RowMenu<'a> {
    pub fn new(scope: String) -> Self;                   // the row automation id
    pub fn section(self, items: Vec<Item<'a>>) -> Self;
    pub fn rename(self, door: Option<AppEvent>) -> Self;  // None: no item
    pub fn duplicate(self, door: Option<AppEvent>) -> Self;
    pub fn delete(self, label: &'static str, door: AppEvent) -> Self;
    pub fn attach(self, ui, row: &egui::Response, events: &mut Vec<AppEvent>);
}
pub fn take_name_focus(ui: &egui::Ui, field: &egui::Response, flag: &mut bool);
```

Example:

```rust
RowMenu::new(format!("rail.toolpaths.{i}"))
    .section(vec![RowMenuItem::new("Generate", AppEvent::Generate(id))])
    .rename(Some(AppEvent::BeginRename(id)))
    .duplicate(Some(AppEvent::Duplicate(id)))
    .delete("Delete", AppEvent::Delete(id))
    .attach(ui, &row_response, &mut events);
```

The order is fixed, whatever order the caller uses: the sections (a separator between them), a separator, Rename, Duplicate, a separator, Delete in `tokens::DANGER`. The "…" button and a right click on the row open the same items with the same ids.

## Differences from the design

1. `DropDown::show_in(ui, row)` became the modifier `.in_row(row)` and one terminal per content kind (`items`, `groups`, `show_ui`). Reason: one type serves a row and a free box, and the groups and the free content need different arguments.
2. The terminals return `DropDownResponse`, not `bool`. Reason: a caller needs the response (hover, rect) and the test needs `rects`. `.changed` is the bool.
3. `.label(..)` is new: the automation label of a box outside a row.
4. The `RowMenu` button local id is `more`, not `menu`. Reason: Stage 0 ids (`stage0_report.md`) use `<row>.more` (for example `rail.toolpaths.<i>.more`). The right-click menu records `<scope>.context` and scopes its items under `<scope>.more`, so one item has one id.
5. The design left `Item` open. I defined `Item::{new, toggle, submenu}` with `enabled` and `hover`.
6. `AppEvent` is not `Clone`. `fill` returns the clicked path, and `attach` then moves the door out.
7. The segmented case of `pick` draws no field-state outline (`ChoiceRow` has none). The `DropDown` case keeps the `PropRow` state.
8. `RowMenu::attach` draws the "…" button in a square of the row height at the right end of `row.rect`. The caller must keep that square free.
9. `ELLIPSIS` is a pub const in `row_menu.rs`; the arrow list is char literals so that the glyph test (`glyph_tests.rs`) does not scan it.
10. `PropRow` has two new kit-private getters, `label_text` and `hover_string`, for `choice::pick`.

## The colon assert

Added in `PropRow::new` (`prop_row.rs` 189):

```rust
debug_assert!(!label.ends_with(':'), "a PropRow label ends in a colon: {label:?}");
```

Evidence that no caller trips it: no `PropRow::new("…:")` literal; the label constants (`REST_MACHINING_LABEL`, `FLOOR_FACE`, `BOTTOM_HEIGHT_LABEL`) have no colon; the literals that end in `:` in `ui/properties` and `components` go to `ui.label`, `ValueRow` or `RichText`, not to `PropRow::new`; the 66 COMPAT callers do not call `PropRow::new`. The debug gate tests below ran green with the assert.

## Files and line ranges

- `crates/rs_cam_viz/src/ui/components/drop_down.rs`: new, 1-319.
- `crates/rs_cam_viz/src/ui/components/choice.rs`: new, 1-43.
- `crates/rs_cam_viz/src/ui/components/row_menu.rs`: new, 1-335.
- `crates/rs_cam_viz/src/ui/components/mod.rs`: three `pub mod` lines and two `pub use` lines.
- `crates/rs_cam_viz/src/ui/components/prop_row.rs`: the assert (about 185-195) and the getters (209-220), on top of the Stage 0 edits.
- `crates/rs_cam_viz/src/ui/components/choice_row.rs`: calls `super::prop_row::label_cell`.
- `crates/rs_cam_viz/tests/component_contracts_up2.rs`: Stage 2 section 1014-1413 (helpers and four tests).
- `crates/rs_cam_viz/src/ui/CLAUDE.md`: §2.8 text (the four lines and `## Words`). 3,998 bytes. The automation line keeps its meaning in shorter words.
- `crates/rs_cam_viz/src/ui/components/CLAUDE.md`: the three new files; the COMPAT line reworded (3,958 characters).
- `planning/folder_notes/rs_cam_viz__ui.md`: the facts cut from `ui/CLAUDE.md` (`draw_trace_badge`, the tab names, `role_of_tone`, `CheckRow::worse_than`, the empty allow-list, `DebugSpanKind::help`, `FeedModulationSwitch::label`, `draw_emitted_feeds_line`, the `import_modal.rs` commit rule).

## Tests

- `a_drop_down_fills_the_control_column_s2`: at 340 and 240 pt the box equals `rects.control` within 1 pt; the record is Dropdown with open `Some(false)`; a free box fills the column.
- `a_drop_down_text_has_no_arrow_glyph_s2`: an items box and a grouped box with a filter; each opens on a click; no painted text holds an arrow glyph.
- `the_choice_rule_switches_at_four_s2`: 3 options give 3 Segmented records and no Dropdown; 4 give one Dropdown and no Segmented.
- `delete_is_last_after_a_separator_s2`: the caller adds Delete first; the order is generate, cutting_moves, rename, duplicate, delete; one separator between Duplicate and Delete; Delete is DANGER; a click sends its door; the right-click menu has the same ids.

## Injections (each restored with `command cp -f` from a scratchpad copy; `cmp` confirmed)

- 3, Delete block moved before Rename in `fill`: red. `delete_is_last_after_a_separator_s2` "the row menu order", left `[.., delete, rename, duplicate]`. `test result: FAILED. 26 passed; 1 failed`.
- 4, `SEGMENTED_MAX = 4`: red. `the_choice_rule_switches_at_four_s2` "four values must paint one box and no segmented button", left `(4, 0, 5)` right `(0, 1, 0)`. `test result: FAILED. 26 passed; 1 failed`.
- 5, `.selected_text(format!("{selected} \u{25BE}"))`: red. `a_drop_down_text_has_no_arrow_glyph_s2` "a drop-down painted the arrow glyph in \"Raster ▾\"". `test result: FAILED. 26 passed; 1 failed`.

## Proof commands (all `CARGO_LANE_SLOTS=1 timeout .. scripts/cargo_lane.sh`)

- `test -p rs_cam_viz -q --test component_contracts_up2 -j 4`: `test result: ok. 27 passed; 0 failed`.
- `test -p rs_cam_viz -q --lib -j 2 -- --test-threads 2 ui::components ui::automation`: `test result: ok. 49 passed; 0 failed; 694 filtered out`.
- `test -p rs_cam_viz -q -j 4 --test the_inspector_draws_only_kit_rows_w6 --test ui_string_hygiene --test panels_read_the_token_module_up1 --test component_contracts_up2`: ok 27, ok 10, ok 3, ok 2.
- `clippy -p rs_cam_viz --all-targets -j 4 -- -D warnings`: exit 101, one error only, in `tests/a_suggest_button_states_its_value_m14.rs:118:14` (known red, other session). Cargo stops at that target.
- `clippy -p rs_cam_viz --lib --test component_contracts_up2 -j 4 -- -D warnings`: exit 0.
- `clippy -p rs_cam_viz --lib --profile test -j 4 -- -D warnings`: exit 0.
- `rustfmt --edition 2024 --check` on the seven changed Rust files: clean.

## Known red that is not mine

- `a_suggest_button_states_its_value_m14` clippy error (above). The other two named clippy reds did not show in this run; cargo can stop before it checks them.
- I did not run `the_strategy_row_carries_the_suggest_chip_g_d` (outside my filter).

## What P2, P3 and P4 must know

- Use `choice::pick` for a value pick in a `PropRow`; use `DropDown` directly only for grouped lists, a filter or custom content. Remove the old `combo_param`/`combo_in_row`/`combo_control` (`linking_dressup.rs` 257/270/282) when you move their callers.
- A `DropDown` text must not hold `▼ ▾ ▶ ▸`; a debug build panics in `DropDown::new`. Remove the " ▾" from any old selected text.
- The `RowMenu` scope is the whole row id; the button id is `<scope>.more`. This matches the Stage 0 rail ids, so `get_ui_widgets` ids do not change when a rail moves to `RowMenu`.
- Keep a square of row height free at the right end of the row for the "…" button.
- Rename and Duplicate take `Option`; pass `None` where no command exists (ruling). Delete is always last; do not add a Delete item in a section.
- `take_name_focus` focuses the name field once and scrolls to it; call it in the frame that draws the field.
- P3 deletes `kv_row.rs` and `value_row.rs`. P3 does not own `components/CLAUDE.md`; the lead must remove the COMPAT line there after P3.
- A new `PropRow` label must not end in a colon (debug assert).
- Warning: rustfmt of `components/mod.rs` reformats sibling files (for example `suggest.rs`). Format leaf files only; check `mod.rs` with `--check`.
