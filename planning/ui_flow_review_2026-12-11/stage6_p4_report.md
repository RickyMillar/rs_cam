# Stage 6 P4 report: the legend chips are switches and show their scale (and L6)

Status: in the tree, NOT committed. The design is `STAGE6_DESIGN.md` §2.4, §3 step 4, §4.

## What the code does

- The legend is ONE line of chips (`legend_rail::draw`). A chip is a button.
  A click opens the chip popover; a second click closes it.
- `active_chips(state)` groups the rail lines (`active_lines`, unchanged) by
  chip key. The "Moves" chip is always first.
- More and the chip popovers share one area, `POPOVER_AREA_ID`. Only one
  popover is open at a time. `OverlayPanelState::toggle_legend` closes More,
  and `toggle_more` closes the chip popover.
- New state: `OverlayPanelState::legend_open: Option<&'static str>` (the key
  of the open chip, or `"folded"`). No other new flag.
- Escape order (`close_one_for_escape`): the rest confirm, the chip popover,
  More, the catalogue. `app/input.rs` needs no change.
- A click outside the legend and outside the popover closes the chip
  popover. `close_on_outside_click` moved from `viewport_overlay.rs` to
  `legend_rail.rs`, with `POPOVER_AREA_ID`.
- Each write goes through `registry::set_overlay` or `toggle_overlay`
  (through `panel::draw_control` for a check row).

## Each chip

| Key | Shows when | Popover | End labels and source |
|---|---|---|---|
| `moves` | a toolpath result can draw in the workspace (row `cutting_moves` listed and ready), L5 | Cutting moves, Rapids, Colour (`choice::pick` of the ready move-colour rows; the hover names each refused row and its reason), the span rows (Normal colour only), Entry markers, Tool profile ghost; then the key of each move line | Engagement: the `scale_key` ramp labels. Advance per tooth: none (classes) |
| `rest` | the rest heatmap draws | Hide (`rest_heatmap`), key, caveats | `scale_key` ramp labels of `Legend::RestHeatmap` |
| `reach` | the reach map draws, or its status line | Hide (`reach_map`), key, caveats | none (the chip text gives the unreachable share) |
| `tier_map` | the tier map draws | Hide (`tier_map`), key | none (classes) |
| `deviation` | the Deviation stock colour draws | Hide (`stock_colour_deviation`), key, caveats | "−1 mm", "+1 mm" from the `scale_key` labels "Over-cut −1 mm", "+1 mm remaining" |
| `by_height` | the By height stock colour draws | Hide (`stock_colour_by_height`), key | "low", "high" from `scale_key` |
| `height_planes` | the height planes draw | Hide (`height_planes`, only when the row is on), key, caveats | none |
| `collisions` | collisions draw | the Collisions switch, key | none |
| `area_regions`, `selection`, `stock_materials` | their lines draw | Hide (`area_regions`; `selection_states`, `open_path_ends`, `boundary_outline`; `simulated_stock`), key | none |

- `chip_ends` reads the `Key::Ramp { left, right }` of `scale_key`. One rule,
  `short_end`, keeps the first number and its unit. No number is typed twice.
- A Hide button shows only when a row of the chip is on. The Heights tab can
  draw the height planes with the row off; then the popover has no Hide.
- The hover of each chip is "<label>: click for its key and switches".

## The fold rule

- The legend keeps `LEGEND_MAX_WIDTH` (300). The chips draw in one row with
  no wrap. When they do not fit, the rest fold into one "+n" chip. A click on
  "+n" opens a list of the folded chips; a click on an entry opens that chip
  popover.
- The first chip always shows. Its text truncates so that "+n" and the fold
  button fit beside it.
- The fold button (`FOLD_GLYPH`) and `legend_collapsed` stay. Folded, the
  legend is "Legend (n)", n = the chip count.

## L5

- The "Moves" chip shows whenever `cutting_moves` is listed and ready, also
  with Cutting moves and Rapids both off. Then `Chip::dim` is true: the chip
  text is muted and it has no swatch. Its popover still holds both switches.

## L6

- The "Show all" eye beside Generate All is gone. Generate All now fills the
  row. Under it, ONE kit row: label "Draw", `choice::pick` "Selected" | "All",
  row hover "Which toolpaths the viewport draws: the selected one only, or
  every visible one.". A change sends `UiCommand::ToggleShowAllToolpaths`.
- With no toolpath generated, the row is disabled and the hover gives the
  registry reason of `all_toolpaths`.
- The dim card eye hover: "Draws when selected, or with Show all." →
  "Draws when selected, or with Draw: All.".

## Visible changes (before → after)

- A legend chip: hover shows a detail panel → click opens a popover with the
  key, the caveats and the switches.
- A scale chip: swatch and text → left end, swatch, right end, text.
- The legend: wraps to more rows → one line with a "+n" chip.
- The Toolpaths rail: an eye beside Generate All → a "Draw: Selected | All"
  row under it.

## Automation ids

- `legend.chip.<key>`, `legend.chip.folded`, `legend.folded.<key>`.
- `legend.moves.<row id>` (`cutting_moves`, `rapids`, `span_*`,
  `entry_markers`, `tool_profile_ghost`), `legend.moves.colour` (and
  `.palette`, `.engagement`, `.advance_per_tooth`).
- `legend.collisions.collisions`, `legend.<key>.hide`.
- Rename: `rail.toolpaths.show_all` (Button) → `rail.toolpaths.draw`
  (Segmented), with `rail.toolpaths.draw.selected` and `.all` (the choice
  door names them).

## Breaks (no shim)

- `viewport_overlay::POPOVER_AREA_ID` → `legend_rail::POPOVER_AREA_ID`.
- `legend_rail::LEGEND_DETAIL_AREA_ID` removed (no hover detail).
- `DETAIL_MAX_WIDTH` → `LEGEND_POPOVER_MAX_WIDTH`.
- `legend_rail::chip_id(name)` → `chip_id(key)`.
- `StatusLine` gains `chip: &'static str`.
- `toolpath_panel`: `ShowAllEye`, `show_all_eye`, `draw_show_all_eye` removed.

## Moved pins

| Test | Old | New | Why |
|---|---|---|---|
| g_vpstate `hover_reveals_the_long_text_and_only_hover_g_legend` | a hover paints the caveat in `LEGEND_DETAIL_AREA_ID` | renamed `a_chip_click_opens_its_long_text_g_legend`: a hover paints nothing; a click opens `POPOVER_AREA_ID` with the caveat (through "+n" when the chip folds); a second click closes it | the hover detail is gone (§2.4) |
| g_vpstate `a_folded_legend_is_one_chip_g_legend` | "Legend (n)", n = lines; the open legend paints every line name | n = chips; the open legend paints the first chip label | one line: a chip can fold |
| g_vpstate `the_legend_settles_without_a_slide_g_legend` | every line chip lies in the legend; height > 2 × `ROW_DENSE` | every DRAWN chip lies in the legend; at least one chip draws | the one-line rule removes the height claim |
| g_vpstate `escape_closes_one_surface_at_a_time_g_vpstate` | rest confirm, More, catalogue | adds: a chip popover closes More, and Escape closes it before More | `legend_open` |
| e6 `every_toolpath_card_has_an_eye_with_show_all_off_e6` | `rail.toolpaths.show_all` is a Button eye | `rail.toolpaths.draw` is Segmented with `.selected`, `.all`; `show_all` is absent | L6 |
| g_vpdock import | `POPOVER_AREA_ID` from `viewport_overlay` | from `legend_rail` | the move |

`the_toolpath_card_is_five_elements_dc1` needed no change.

## The sentry and its injection

`tests/a_legend_chip_is_its_switch_and_shows_its_scale_e6.rs`, 4 tests:

1. A click on `legend.chip.moves` sets `legend_open`; a click on
   `legend.moves.rapids` flips the Rapids row; the popover stays open.
2. With Deviation on in Simulation, `chip_ends` gives ("−1 mm", "+1 mm") and
   the frame paints both texts. The fixture has no generated toolpath, so the
   deviation chip is first and cannot fold.
3. At 1400 × 700, 860 × 700 and 480 × 600 the legend is one chip row high;
   at least one width folds a chip into `legend.chip.folded`.
4. L5: with both move rows off, the Moves chip is dim and its popover holds
   `legend.moves.cutting_moves`.

Injection: `chip_ends` returns `None` for `Legend::Deviation`. Result: red,
`the_deviation_chip_shows_its_scale_ends_e6` ("the deviation chip ends differ
from the full key"), 3 passed, 1 failed. Restored with `command cp -f` from
the scratchpad copy; `cmp` equal. Then green: 4 passed.

## Gates

- One cargo job ran the 11 brief tests and every test file that names a
  changed file (51 binaries): 50 ok, 1 red
  (`the_dock_states_read_live_state_g_vpstate`, my test: the height planes
  chip folded at 300 pt). One fix (open through "+n"), then
  `test result: ok. 22 passed`.
- After rustfmt, re-run: `a_legend_chip…_e6` 4 ok, `every_object_has_one_eye_e6`
  5 ok, `overlays_registry` 32 ok, `panels_read_the_token_module_up1` 10 ok,
  g_vpstate 22 ok, `ui_string_hygiene` 6 ok, g_vpdock 11 ok, dc1 2 ok.
- `--lib`: `test result: ok. 747 passed; 0 failed; 2 ignored` (no hang).
- `clippy -p rs_cam_viz --all-targets -- -D warnings`: clean.
- `rustfmt --edition 2024 --check`: clean on the 8 files; no cascade.

## Open points

1. At the design width (300 pt), in Simulation with a generated toolpath, the
   Moves chip and the Deviation chip do not fit together. The legend shows
   "Moves · #1" and "+2". The deviation ends then show only after a click
   on "+n". A wider cap, or a shorter chip text, needs a lead ruling.
2. The disabled "Draw" row reads its reason through
   `on_disabled_hover_text` on the `add_enabled_ui` scope response. No test
   proves that egui shows this hover on a disabled scope.
3. `ui/overlays/CLAUDE.md` still says "detail on hover" and "a caveat moves
   to hover". It is not my file.
4. `STAGE6_DESIGN.md` line 38 names the hover "Draws when selected, or with
   Show all."; the code now says "Draw: All".
5. No advisor tool was available, so no advisor call was made.
