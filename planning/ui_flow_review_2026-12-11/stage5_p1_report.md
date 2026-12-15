# Stage 5 P1 report (implementer, 2026-12-16): built, all gates green

Base: HEAD `91b639951`. No commit.

## 1. First stop and rulings (short)

- Stop A: `class_of` drops every `RowKind::NotReady` diagnostic, so the
  merged-list lookup for the Blocked face never matched. L9: `OpInput` gets
  `blocked_by`, from one helper in `run_state.rs`. Done.
- Stop B: the new meta rule hid the move count at 340 for "Done" and "Out
  of date". L10: core `OpReport::status_text`; a word verdict paints the
  word, so the move count paints as at HEAD. Done.
- Finding C: the wrong-tool op is `Not generated`. L11: no verdict change.
  Done; the face paints nowhere (section 9, point 1).
- L12: two "GUI Feeds tab" texts of `mcp_server.rs` say "Passes tab". Done.

## 2. Second stop and rulings (short)

- Stop: for a failed run, `line()` is "Failed: <full refusal>" (D53: 414
  characters). IC1 rule 6 (no painted text over 60 characters) went red.
- L13: `status_text()` gives the word for a `Blocked` op whose run state is
  `RunState::Failed`. A failed run paints "Blocked", as at HEAD. The refusal
  row owns the refusal (G-E). `line()` does not change. IC1 does not move.
- L14: the two red sentries follow: they pin the core `status_text()`.
- L15: the w3g allow rule for the status line text stays, for that row.

## 3. What changed per file

Core (owned):

- `crates/rs_cam_core/src/session/run_state.rs`: new
  `pub(crate) fn refusing_diagnostics(session, index)`, the gate list with
  the `refuses_generation` filter. `toolpath_run_state` builds `blocking`
  from it. One filter, one place.
- `crates/rs_cam_core/src/session/verdict.rs`:
  - `OpInput::blocked_by: Option<String>`. `verdict_report` fills it only
    for an op in `RunState::NotReady`, from the first refusing diagnostic.
  - `assemble`: the merged-list lookup is deleted. Blocked arm: `blocked_by`,
    else the table face of the first blocking id.
  - New `OpReport::status_text()`: `line()` for `ActOn`, `Blocked` (but
    not a failed run, L13), and a `NotGenerated` op with a cause; `word()`
    else. Every variant is named.
  - Tests: `a_blocked_line_names_the_finding_face` (rewritten on
    `blocked_by`), new `the_status_text_is_the_line_only_with_a_reason`
    (a failed run gives "Blocked"; its line still names the reason).
- `crates/rs_cam_core/src/compute/not_set.rs`, `.../session/compute/diagnostics.rs`:
  "Feeds tab" becomes "Passes tab" in one user text each.

Viz (owned):

- `src/ui/components/status_line.rs`: `keep_whole` deleted. One rule: the
  line always truncates at its end; the meta draws only when the whole line
  fits beside it. The field `word` is now `line`.
- `src/ui/components/notes_counter.rs`: a note wraps
  (`TextWrapMode::Wrap`), not truncates. New test
  `a_note_wraps_not_truncates_m16` (it clicks the counter and reads the
  popover galley).
- `src/ui/properties/toolpath_panel/header.rs`: `keeps_whole` deleted.
  `status_word` renamed `status_text`; it reads `OpBanner` (text, line,
  tone of the verdict). No match on the verdict.
- `src/mcp_server.rs`: two description texts, "GUI Feeds tab" to "GUI
  Passes tab". `'feeds'` stays in the `properties_tab` list (L12).
- `src/ui/components/CLAUDE.md` line 14: "(meta only beside a whole line)".
  The file is 3986 bytes.
- `tests/one_verdict_on_every_surface_s1c.rs`: painted ==
  `op.status_text()`; the hover starts with `op.line()`; the banner text ==
  `op.status_text()`.
- `tests/the_inspector_bad_states_w0.rs`: see section 4.

Viz, not owned (type follows of L10; the lead allowed `ui/verdict.rs`):

- `src/ui/verdict.rs`: `banner_line` becomes `op_banner`, which returns the
  new `pub struct OpBanner { verdict, text, line }`.
- `src/ui/properties/mod.rs`: `inspector_banner` returns `OpBanner`;
  `inspector_status_word` renamed `inspector_status_text`; the
  `ToolpathPanelInputs.banner` field type follows.
- `src/ui/properties/toolpath_panel.rs`: the re-export and the banner pass
  follow (`inputs.banner.as_ref()`).
- `src/ui/properties/tests.rs`: `the_blocked_state_word_fits_its_slot_f22`
  is replaced by `the_act_on_line_has_priority_f22` (section 5).
- `tests/freshness_surfaces_g_freshrender.rs`,
  `tests/inspector_header_wraps_g_reachwrap.rs`: they pin `fn status_text(`,
  `banner.text.clone()`, `tone_color(banner.verdict.tone())`,
  `status_text(row.banner)` and `StatusLine::new(&text, colour, hover)`.
- L14 follows. Each reads the status text from
  `state::freshness::verdict_report(..).op(id)`; no string is typed:
  - `tests/the_selection_section_writes_edits_only_p4_3.rs`
    (`a_selection_refusal_has_one_owner_p4_3`): old pin "Blocked"
    (exact); new: a painted text == core `status_text()`, which starts with
    "Blocked: ". The full refusal still paints nowhere; no issue row.
  - `tests/the_geometry_rows_fit_the_inspector_f22.rs`
    (`a_refusal_paints_once_f27`): the same change.
  - `tests/one_place_per_diagnostic_w2b.rs`
    (`the_header_word_is_the_mcp_run_state_w2b`, helper `assert_header`):
    the brief did not name it, but it went red on the same rule ("Pocket /
    no tool": the header painted no bare word). Follow: the verdict of the
    report == the MCP verdict, and above the tab strip the header paints
    exactly one text that is a verdict word or the status text, and that
    text is the status text. One fix attempt; green.

The snapshot `tests/snapshots/mcp_wire_surface.json` does not change: it
holds the parameter descriptions, not the tool descriptions. The pin
regenerate run wrote the same bytes.

## 4. w0 tests

- `a_blocked_op_paints_its_reason_f07`: the dome op paints "Blocked: Tool
  fact not stated". Green.
- `a_wrong_tool_paints_its_reason_f07` (L11): the status text is "Not
  generated" and paints. The face "Wrong tool kind" paints on no tab
  (Geometry, Passes, Heights, Linking) at 340; a probe test showed no
  painted text with "tool" in it. The test does not assert the face; the
  doc comment names the gap.
- New `the_move_count_paints_beside_a_word_f07`: the L10 measure as a
  sentry (section 5).
- `marker(State::Refused)`: at its HEAD value `"Blocked"` (L13).
- `no_field_text_truncates_at_340_w3g`: the status line text is an allowed
  truncation (L15), compared by exact text with
  `inspector_status_text(id, ..)`.

## 5. Meta measure at 340 (L10)

From `the_move_count_paints_beside_a_word_f07` (w0 fixture, Passes tab):

| Family | State | Status text | Cut | Meta |
|---|---|---|---|---|
| Pocket | Out of date | `Out of date` | no | `old: 0 moves` |
| Pocket | to act on (seeded) | `5 to act on: Removes no material` | no | not painted |
| 3D Rough | Out of date | `Out of date` | no | `old: 0 moves` |
| 3D Rough | to act on (seeded) | `5 to act on: Removes no material` | no | not painted |
| 3D Finish | Out of date | `Out of date` | no | `old: 0 moves` |
| 3D Finish | to act on (seeded) | `5 to act on: Removes no material` | no | not painted |

"Done": the w0 fixture has no clean result (every seeded result is "to act
on"). The unit test `the_act_on_line_has_priority_f22` draws a `Clear`
banner at 340 and asserts that "Done" and "12345 moves" paint.

## 6. Injections

| Injection | Result |
|---|---|
| core: ignore `blocked_by` (`op.blocked_by.filter(\|_\| false)`) | red: `a_blocked_line_names_the_finding_face` and `the_status_text_is_the_line_only_with_a_reason`, `left: "Blocked: Value not set"`, `right: "Blocked: Tool fact not stated"` |
| `notes_counter.rs`: `.truncate()` again | red: `a_note_wraps_not_truncates_m16`, "the note truncates" |
| `status_line.rs`: meta rule without the line width | red: `the_act_on_line_has_priority_f22`, "at 280: the move count paints beside a cut line" |
| `header.rs`: paint `banner.verdict.word()` | red: `a_blocked_op_paints_its_reason_f07` (paints "Blocked") and `the_move_count_paints_beside_a_word_f07` ("To act on") |

Each file was restored with `command cp -f` from a scratchpad copy.

## 7. Gate results (final tree)

| Gate | Result |
|---|---|
| core `--lib verdict` | `test result: ok. 42 passed; 0 failed` |
| core `--lib run_state` | `test result: ok. 0 passed` (no lib test has the name) |
| core `--lib not_set` | `test result: ok. 1 passed; 0 failed` (before L13) |
| core `--lib diagnostics` | `test result: ok. 57 passed; 0 failed` (before L13) |
| core `--test one_run_state_for_every_surface_w1` | `test result: ok. 6 passed; 0 failed` |
| viz `--test the_selection_section_writes_edits_only_p4_3` | `test result: ok. 2 passed; 0 failed` |
| viz `--test the_geometry_rows_fit_the_inspector_f22` | `test result: ok. 6 passed; 0 failed` |
| viz `--test one_place_per_diagnostic_w2b` | `test result: ok. 4 passed; 0 failed` |
| viz `--test the_inspector_text_is_bounded_ic1` | `test result: ok. 7 passed; 0 failed` (no cap moved) |
| viz `--test one_verdict_on_every_surface_s1c` | `test result: ok. 2 passed; 0 failed` |
| viz `--test the_inspector_bad_states_w0` | `test result: ok. 6 passed; 0 failed` |
| viz `--test the_inspector_draws_only_kit_rows_w6` | `test result: ok. 3 passed; 0 failed` |
| viz `--test the_issue_stack_is_capped_w6` | `test result: ok. 3 passed; 0 failed` |
| viz `--test inspector_header_wraps_g_reachwrap` | `test result: ok. 5 passed; 0 failed` |
| viz `--test mcp_wire_surface_pin` | `test result: ok. 2 passed; 0 failed` |
| viz `--test ui_string_hygiene` | `test result: ok. 2 passed; 0 failed` |
| viz `--test component_contracts_up2` | `test result: ok. 27 passed; 0 failed` |
| viz `--test freshness_surfaces_g_freshrender` | `test result: ok. 6 passed; 0 failed` |
| viz `--test the_inspector_nests_once_dc5` | `test result: ok. 5 passed; 0 failed` |
| viz `--lib -- --test-threads 2` | `test result: ok. 752 passed; 0 failed; 2 ignored` |
| `rs_cam_mcp` | `test result: ok. 42 passed; 0 failed` |
| workspace clippy, all targets, the three core features, `-D warnings` | clean (rc 0), after one `manual_contains` fix in the p4_3 follow |
| `rustfmt --edition 2024 --check`, every changed `.rs` file | clean |

Not run: the CLI tests (no CLI test names a changed text).

## 8. Breaks

- `ui::verdict::banner_line` is deleted; `op_banner` returns `OpBanner`.
- `properties::inspector_status_word` is renamed `inspector_status_text`.
- `StatusLine::keep_whole` and `HeaderRow::keeps_whole` are deleted.
- The inspector status line paints the core line for `ActOn`, a not-ready
  `Blocked` op and a waiting `NotGenerated` op, not the word. A failed run
  still paints "Blocked".

## 9. Open points

1. F07 b (L11, design "Open after P1"): an op with no result and a wrong
   tool reads "Not generated". The face "Wrong tool kind" paints on no tab
   of the panel at 340 (probe: Geometry, Passes, Heights, Linking). A
   later part (P1b) owns it.
2. "Feeds tab" stays in code comments only (core `session/mod.rs`,
   `save.rs`, `project_file.rs`, `feeds/suggest/apply.rs`; viz comments).
3. `one_place_per_diagnostic_w2b.rs` is a follow outside the L14 list; the
   lead reviews it by path.

## Lead closure (2026-12-16)

- Reviewed by path. Lead gates on the final tree: core `--lib verdict` 42
  passed; core `--test` w1, k6 and g_pillclamp green; 109 viz test files
  green (every source-scan file plus the P1 files); viz `--lib` 752
  passed; `rs_cam_mcp` 42 passed; the `rs_cam_cli` suite green; workspace
  clippy clean; release build from this tree.
- Captures at 1400 × 700 (dome fixture, toolpath 0, Passes):
  `s5_p1_status_not_generated.png` (the word, as at HEAD) and
  `s5_p1_status_blocked.png` (tool T1 with centre cutting not known: the
  status line reads "Blocked: Tool fact not stated", the Tool row is
  red, "Generate" is off).
- Open:
  - F07 (b): an op with no result and a wrong tool reads "Not generated";
    the cause is the hover of the red Tool row only (part P1b).
  - The face "Tool fact not stated" does not name the fact. The detail
    ("state centre cutting for tool T1") is in the hover. A face per fact
    is a core text change in `from_preconditions.rs`.
