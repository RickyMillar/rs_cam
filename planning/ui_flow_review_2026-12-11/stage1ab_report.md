# Stage 1, items 1 and 2: report (2026-12-12)

Scope: `FIX_PLAN.md` Stage 1, item 1 (M10 obstacle form, 1b refusal text)
and item 2 (M14 suggest buttons). The implementer made no commit.

## Item 1b: the 30 x 15 box refusal. Verdict: geometry defect. STOP.

The brief says: if the cause is a geometry defect, stop, report the
numbers and the code location, and change neither the geometry nor the
message. The cause is a geometry defect. Core is not changed. The message
is not changed. The FIX_PLAN proof ("names Obstacle 1") is NOT met.

Fixture: `~/.cache/rs_cam_simperf/obst/dome_job_obstacle.toml`, toolpath 0
(3D Adaptive, Model Silhouette, user offset +6, tool 6 mm; the code offset
is -(+6), outward). Areas in mm².

| Quantity | Value |
|---|---|
| Silhouette outline area | 1619.88 |
| Outline bbox | [-0.25,-0.25]..[40.25,39.75] |
| Keep-out footprint (box + clearance 3, no tool radius) | 749.25 |
| Footprint bbox | [-3.01,-3.01]..[33.01,18.01]; it crosses the outline on the -x and -y edges |
| Area after `subtract_keepouts` (reported) | 870.63 (wrong: `Polygon2::area` subtracts the whole hole) |
| `has_self_intersection` of the result | false |
| Grid count, 0.05 mm cells: outline | 1619.9 |
| Grid count: outline minus footprint (true area) | 1015.0 |
| Grid count: footprint inside the outline | 604.9 |
| Grid count: grown outline | 2695.2 |
| Grid count: grown outline minus footprint (expected boundary) | 1946.9 |
| Crossing case: the offset | 0 pieces, failure None → Collapsed → `Ok(None)` → the refusal |
| Positive control: footprint scaled and moved fully inside (area 187.31) | the offset gives 1 piece, area 2695.22, 0 holes |

The defects:

1. `crates/rs_cam_core/src/geometry/boundary.rs:326` `subtract_keepouts`
   pushes the keep-out footprint as a raw hole. It does no boolean
   difference. A footprint that crosses the outline gives an invalid
   polygon (a hole outside its exterior). The offset then collapses it to
   nothing, and the op refuses with "no boundary area".
2. The positive control shows a second defect. The outward user offset
   (`apply_user_boundary_offset`, about `generation.rs:1151`) runs AFTER
   the subtract (`session/compute/generation.rs:1142`). The offset grows
   the outline and loses the hole. The keep-out clearance goes away and
   no message tells the operator.

The same pattern (raw holes, then an offset):
`geometry/region_set.rs:128` (`processed` drops a collapsed region and
gives no message), `session/compute/execute/territory.rs:442` and `:453`.
Tests near the code: `boundary.rs:1827-1855` (`subtract_keepouts_adds_holes`).

A scratch test in `generation.rs` gave these numbers. The implementer
removed it; `generation.rs` has no diff.

## Item 1a: the obstacle form (M10). Done.

| File | Lines (after the edit) | Change |
|---|---|---|
| `crates/rs_cam_viz/src/ui/properties/obstacles.rs` | 10-15, 79-80, 101-103, 113-117, 198-216, 300-304, 382-416 | `ObstacleEditorInputs::is_new`; `EditorAction::Remove` → `Delete`; `draw_list` returns `true` on "+ Add Obstacle" and sends no event; heading "New obstacle"; new-draft hovers; "Delete" only on a stored obstacle |
| `crates/rs_cam_viz/src/ui/properties/panel_apply.rs` | 282-350 | `apply_obstacle_draft(state, setup_index, stored: Option<&Obstacle>, obstacle) -> Result<ObstacleId, String>`: `None` adds with `Command::AddObstacle` and the next free id; one undo step |
| `crates/rs_cam_viz/src/ui/properties/mod.rs` | 1690-1750, 1791-1840 | "+ Add" opens the editor on `Obstacle::new_default_box(next_obstacle_id(..))` and selects it; Apply on a new draft adds it and selects the stored id; Cancel on a new draft goes back to the setup. The foreign `Scope::enter` line at 265 stays. |
| `crates/rs_cam_viz/src/controller/tests/crud.rs`, `undo.rs` | the obstacle tests | add through the form; new test `a_new_draft_takes_the_next_free_id_and_a_refusal_adds_nothing_m10` |
| `crates/rs_cam_viz/src/controller/holder_clearance_staleness_g_holderstale.rs` | one call | `&stored` → `Some(&stored)` |
| NEW `crates/rs_cam_viz/tests/the_obstacle_form_adds_on_apply_only_m10.rs` | all | two arms: Cancel on a new draft; Apply on a new draft |

The MCP `add_obstacle` path does not change.

Injections (each restored with `command cp -f` from a copy outside the
repository):

- I1 (mod.rs): "+ Add" applies at once (the old shape). The Cancel arm goes
  red: "the add writes nothing to the session". The Apply arm stays green.
- I2 (obstacles.rs): "Delete" shows on a new draft. The Cancel arm goes red:
  "a new draft has no Delete button".
- I3 (panel_apply.rs): no undo push on a new add. The Apply arm goes red:
  "one undo step left: 0 right: 1".

## Item 2: buttons that write a value state it (M14). Done.

| File | Lines (after the edit) | Change |
|---|---|---|
| `crates/rs_cam_viz/src/ui/feeds/envelope.rs` | 25-45 (doc), 146-205, 925-1000, 1020-1050, 1095-1130 | `USE_SUGGESTED`, `USE_PICKED`, `suggested_value_text`, `proposal_writes`; `draw_envelope` takes `previews`; the header button has a text label; the proposal hover appends "Writes: …"; `APPLY_GLYPH` deleted |
| `crates/rs_cam_viz/src/ui/properties/linking_dressup.rs` | 118-190, 653-660 | `suggest_action(value, suffix)` → "Use 2.73 mm"; with `Suggestion::writes` the hover says "Use the suggested cut (source: …). Writes: …" |
| `crates/rs_cam_viz/src/ui/components/suggest.rs` | 1-10, 30-90, 95-110 | `Suggestion::writes`; `SuggestButton::field(source, label)` draws the label, not the glyph |
| `crates/rs_cam_viz/src/ui/properties/pills.rs` | 50-75, 205-225 | a funnel pill sets `writes` from the whole dry run |
| `crates/rs_cam_viz/src/ui/components/number.rs` | test constructor | `writes: None` |
| `crates/rs_cam_viz/src/ui/components/value_row.rs` | 200-215 | the kit field button reads "Use <value><unit>" |
| `crates/rs_cam_viz/src/ui/properties/operations/surface_3d.rs` | 199-218 | the Strategy button reads "Use <strategy>" |
| `crates/rs_cam_viz/src/ui/properties/toolpath_panel/tabs/passes.rs` | 85-93 | passes `entry.feeds_memo.previews()` |
| tests: `envelope_k2b/mod.rs`, `the_chart_kit_draws_the_envelope_p17.rs`, `every_limit_is_drawn_and_named_p5d.rs`, `p17_visual_snapshots.rs`, `the_envelope_plot_shows_only_what_limits_the_cut_p5c.rs` | the `draw_envelope` call | new `previews` argument (`None`) |
| `crates/rs_cam_viz/tests/a_plot_click_writes_nothing_until_apply_k2b.rs` | doc, 44-60, 95-150 | finds the header button by its label: "Use suggested" with no candidate, "Use picked cut" with one |
| NEW `crates/rs_cam_viz/tests/a_suggest_button_states_its_value_m14.rs` | all | the real Passes tab of a Pocket: header "Use suggested"; Depth/pass "Use 3.00 mm"; no "⚡ <number>" text; the hover lists "Writes: Depth/pass 3.00 mm, … Feed …, Spindle …"; one click on the label sends one `ApplyFeedsPick { Proposal }` |
| `FEATURE_CATALOG.md` | 3D Adaptive row; obstacles bullet | Strategy button text; the M10 form text. The file also holds a foreign edit (`get_ui_widgets` line); that line is not mine. |

Labels, old → new:

| Where | Old | New |
|---|---|---|
| Geometry pill (Depth/pass, Stepover, …) | `⚡ 2.73` | `Use 2.73 mm` (no decimals at 100 or more: `Use 4000 mm/min`) |
| Envelope header, no candidate | `⚡` | `Use suggested` |
| Envelope header, a candidate stands | `⚡` | `Use picked cut` |
| Strategy row (3D Adaptive) | `⚡` | `Use Geodesic Adaptive` / `Use Contour Parallel` |
| Kit `ValueRow` field button | `⚡` | `Use <value><unit>` |
| Obstacle form, stored obstacle | `Remove` | `Delete` |
| Obstacle form, new draft | (heading `Obstacle`, `Remove`) | heading `New obstacle`, no Delete |

Hover, old → new: a funnel pill said "Suggest X = v (source) — the same
value Apply writes. Click to overwrite this field only." That was false:
the click applies the whole proposal. Now: "Use the suggested cut (source:
…). Writes: Depth/pass 3.00 mm, Stepover … mm, Feed … mm/min, Plunge …
mm/min, Spindle … rpm." The header proposal hover keeps the
`proposal_hover` sentence (p29_10 asserts it) and appends the same
"Writes: …" list. A fallback pill (no dry-run value) keeps
`suggest_hover`.

What the buttons compute and write does not change.

Injections (each restored by an exact `sed` back-edit, because
`linking_dressup.rs` and `pills.rs` hold foreign edits):

- J1 (linking_dressup.rs): `suggest_action` gives the old `⚡ <value>`.
  `a_suggest_button_states_its_value_m14` goes red at :228 ("the
  Depth/pass row paints \"Use 3.00 mm\"").
- J2 (pills.rs): `writes = None`. The test goes red at :248 ("the action
  hover lists the writes").

Harness trap (in the test doc): `set_everything_is_visible(true)` paints
the sizing pass too, and that second copy of the button takes the click.
The test does not set it.

## Proof

Each command ran as `CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh
test -p rs_cam_viz -j 2 … -- --test-threads 2`.

`--lib obstacle`: `test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 730 filtered out`

`--test` set, one run:

| Test | `test result:` |
|---|---|
| a_suggest_button_states_its_value_m14 | ok. 1 passed; 0 failed |
| the_obstacle_form_adds_on_apply_only_m10 | ok. 2 passed; 0 failed |
| a_plot_click_writes_nothing_until_apply_k2b | ok. 2 passed; 0 failed |
| the_card_shows_one_planned_row_and_a_drawer_p29_10 | ok. 1 passed; 0 failed |
| apply_contract_a3 | ok. 16 passed; 0 failed |
| the_inspector_draws_only_kit_rows_w6 | ok. 3 passed; 0 failed |
| ui_string_hygiene | ok. 2 passed; 0 failed |
| component_contracts_up2 | ok. 23 passed; 0 failed |
| the_geometry_rows_fit_the_inspector_f22 | ok. 6 passed; 0 failed |
| the_inspector_text_is_bounded_ic1 | ok. 7 passed; 0 failed |
| the_envelope_plot_shows_only_what_limits_the_cut_p5c | ok. 6 passed; 0 failed |
| every_limit_is_drawn_and_named_p5d | ok. 4 passed; 0 failed |
| the_chart_kit_draws_the_envelope_p17 | ok. 3 passed; 0 failed |
| the_envelope_plot_marks_the_operator_and_the_proposal_k2b | ok. 1 passed; 0 failed |
| p17_visual_snapshots | ok. 0 passed; 0 failed; 3 ignored (not re-blessed) |
| the_gui_reads_the_session_suggest_door_p29_9 | ok. 2 passed; 0 failed |
| the_feeds_lock_holds_one_field_w3k | ok. 1 passed; 0 failed |
| the_panel_feeds_run_once_per_input_f216 | ok. 2 passed; 0 failed |
| the_recommended_column_is_what_apply_writes_g_recomapplied | ok. 3 passed; 0 failed |
| panels_read_the_token_module_up1 | ok. 10 passed; 0 failed |

After the lint fixes below, the two new sentries ran again:
`a_suggest_button_states_its_value_m14`: `test result: ok. 1 passed; 0 failed`;
`the_obstacle_form_adds_on_apply_only_m10`: `test result: ok. 2 passed; 0 failed`.

Full `--lib`:

- Run 1: did not compile. The cause is a foreign file:
  `ui/components/drop_down.rs:103` E0277 (`impl Hash: AsId`). I did not
  touch it. The retry after 5 minutes compiled.
- Run 2: `test result: FAILED. 740 passed; 1 failed`. The failure is
  `ui::properties::tests::the_strategy_row_carries_the_suggest_chip_g_d`:
  "one chip, no write left: (0, ..) right: (1, ..)". The test counts a
  painted "⚡" text, and M14 renames that chip.
- Moved pin (`crates/rs_cam_viz/src/ui/properties/tests.rs`, about 1690-1775):
  the counted text changes from `"\u{26A1}"` to `"Use Geodesic Adaptive"`.
  The doc and the comment are updated. The assertions and the click path
  do not change.
- Run 3: `test result: ok. 741 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out`.

`clippy -p rs_cam_viz --all-targets -- -D warnings`:

- Run 1 and run 2 were red in my two new test files: `indexing_slicing`
  and `panic`. The fixes:
  - m14 uses `.first().expect(..)`.
  - m10 gets a file-level `#![expect(clippy::indexing_slicing, clippy::panic, reason)]`.
- Run 3: exit 0, no warning from the workspace.

Core and `rs_cam_mcp` are not changed, so their tests did not run.
`rustfmt --edition 2024 --check` is clean on each changed file.

## Breaks

- `panel_apply::apply_obstacle_draft` takes `stored: Option<&Obstacle>` and
  returns `Result<ObstacleId, String>`.
- `obstacles::EditorAction::Remove` is renamed `Delete`.
- `obstacles::draw_list` is `#[must_use]` and returns `bool`; it no longer
  sends `AppEvent::AddObstacle`.
- `envelope::draw_envelope` takes a new `previews` argument.
  `envelope::APPLY_GLYPH` is deleted.
- `SuggestButton::field` takes a label. `Suggestion` has the new field
  `writes`.
- `linking_dressup::suggest_action` takes the unit suffix.

## Not done, open points

- Item 1b: no fix and no message change. The operator rules on the fix
  (a boolean difference before the offset, or the offset before the
  subtract, in the four places above).
- `AppEvent::AddObstacle` and `handle_add_obstacle`
  (`controller/events/model.rs`) still add at once, but no product surface
  sends the event now. Deletion needs `ui/mod.rs`, `controller/events/mod.rs`
  and `model.rs`; they belong to another session. One test
  (`holder_clearance_staleness_g_holderstale.rs`) still sends it.
- The obstacle list row keeps "Remove" (and its context menu "Delete"); only
  the form button is "Delete".
- A stale new draft can stay in `state.panels.obstacle_editor` after a focus
  change. It is harmless: "+ Add" overwrites it, and an MCP add of the same
  id closes it.
- The "Use picked cut" hover names ap and ae, but lists no speed values.
- `suggest_hover` (`components/number.rs`) still says "Click to overwrite
  this field only." for a fallback pill; that is true there.
- The card buttons "⚡ Apply all — changes the cut" and "⚡ Speeds only —
  holds the cut" keep their glyph prefix (they have text; F24, Stage 2).
  The passive `SUGGESTED_GLYPH` mark in `feeds_speeds.rs` stays.
- `ui/tokens.rs:839` doc text still cites "⚡ 0.83"; the file is not mine.
