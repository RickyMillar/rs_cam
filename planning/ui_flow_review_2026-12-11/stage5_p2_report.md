# Stage 5 P2 report: the drawer header has a noun

Base: HEAD `348b7109f`. No commit.

## What I built

- `Details` (`crates/rs_cam_viz/src/ui/components/data_table.rs`): I deleted
  `Details::count(n)`. I added `Details::counted(n, one, many)` and a
  private `Counted` struct.
- `header_text()`: with a count, it reads "1 {one}" for n = 1 and
  "{n} {many}" for every other n (0 too). Then " · {tail}" when a tail
  exists. With no count, it reads the label, then " · {tail}".
- The `label` stays the automation id (`WidgetKind::Drawer`). No id changes.
- The module doc now says "6 skipped items" in place of "Skipped items · 6".
- New unit test `a_counted_header_reads_n_noun` in `data_table.rs`.

## Sites (the design counted nine; `rg` finds nine and no other)

| File:line (HEAD) | Header before | Header after | Noun and reason |
|---|---|---|---|
| `src/ui/feeds/compare.rs:456` (`LIMITS_DETAILS`) | "Limits · n · k over" | "n limits · k over" | limit / limits (design) |
| `src/ui/feeds/compare.rs:738` (`RECOMMENDED_DETAILS`) | "Recommended · n" | "n recommended values" | recommended value / values (design) |
| `src/ui/feeds/compare.rs:381` (`NO_NUMBER_LABEL`) | "no number · n" | "n rows with no number" | row with no number / rows with no number (design) |
| `src/ui/properties/lineage.rs:276` (`LINEAGE_LABEL`) | "Lineage · n" | "n facts used" | fact used / facts used (ruling L3) |
| `src/ui/sim_diagnostics.rs:1477` | "Cut groups · n" | "n cut groups" | cut group / cut groups (design) |
| `src/ui/properties/selection_section.rs:1517` (`SKIPPED_ITEMS`) | "Skipped items · n" | "n skipped items" | skipped item / skipped items; the count is the sum of the skipped items |
| `src/ui/properties/feeds_speeds.rs:1074` | "Details · n" | "n details" | detail / details. The rows are mixed: commanded advance, vendor band, limited by, feed vs commanded, modulated, strategy |
| `src/ui/properties/model_sim_panels.rs:309` | "Details · n" | "n details" | detail / details. The rows are mixed: BREP faces, adjacency, surface types, items, layers, polygons |
| `src/ui/properties/model_sim_panels.rs:507` | "Details · n" | "n edits" | edit / edits (design) |

`compare.rs:421` (no count, a tail: "planner cap · 6 within") does not
change. The "k over" tail keeps its text and its tone (`TEXT_MUTED`, as
before). No count and no tail goes away.

## Injection

Swap `one` and `many` in `header_text`:

```
panicked at crates/rs_cam_viz/src/ui/components/data_table.rs:852:9:
  left: "1 limits"
 right: "1 limit"
test result: FAILED. 0 passed; 1 failed; ... 755 filtered out
```

I restored the file from a copy outside the repository. Then the test is
green: `test result: ok. 1 passed; 0 failed; ... 755 filtered out`.

## Moved pins

| Test | Old | New | Why |
|---|---|---|---|
| `the_card_shows_one_planned_row_and_a_drawer_p29_10.rs:373` | `"Limits · {n} · {over} over"` / `"Limits · {n}"` | `"{n} limits · {over} over"` / `"{n} limits"` ("1 limit" for 1) | P2 text. The rule (the header states the over count) stays. |
| `the_lineage_is_one_closed_details_k8.rs:127` | `"{LINEAGE_LABEL} · {n}"` | `"{n} facts used"` ("1 fact used" for 1) | L3. The import of `LINEAGE_LABEL` goes (unused). |
| `the_limit_rows_read_their_own_bound_g_ownbound.rs:287` | `starts_with("Cut groups")` | `ends_with(" cut groups") \|\| ends_with(" cut group")` | P2 text. The page still ends at the drawer header. |
| `tabular_data_reads_one_table_ic2.rs:250` | `starts_with("Recommended ·")` | `contains(" recommended value")` | P2 text. The chart label "Recommended" still does not match (capital letter, no count). |
| `the_geometry_rows_fit_the_inspector_f22.rs:659` | `starts_with("Skipped items · ")` | `ends_with(" skipped items") \|\| ends_with(" skipped item")` | P2 text. |
| `the_inspector_text_is_bounded_ic1.rs:426` | comment "Limits · n" | comment "n limits" | Comment only. No cap moves. |

`the_inspector_nests_once_dc5.rs:168` reads `DETAILS_LABEL`, which stays
(the label is the id). It needs no change.

## IC1

No cap moves. The longest new header is about 23 characters ("12 rows with
no number"). No header comes near the 60-character face limit.

## Gates

All through `scripts/cargo_lane.sh`, `-j 2 -- --test-threads 2`.

```
the_lineage_is_one_closed_details_k8                 test result: ok. 1 passed; 0 failed
the_card_shows_one_planned_row_and_a_drawer_p29_10   test result: ok. 1 passed; 0 failed
the_limit_rows_read_their_own_bound_g_ownbound       test result: ok. 10 passed; 0 failed
the_geometry_rows_fit_the_inspector_f22              test result: ok. 6 passed; 0 failed
tabular_data_reads_one_table_ic2                     test result: ok. 3 passed; 0 failed
the_inspector_text_is_bounded_ic1                    test result: ok. 7 passed; 0 failed
component_contracts_up2                              test result: ok. 27 passed; 0 failed
no_surface_matches_a_limit_p29_10                    test result: ok. 5 passed; 0 failed
the_inspector_nests_once_dc5                         test result: ok. 5 passed; 0 failed
the_simulation_page_is_summary_first_dc6             test result: ok. 8 passed; 0 failed
cut_metric_cards_read_the_gate_g_cutcards            test result: ok. 22 passed; 0 failed
the_sim_inspector_is_tabbed_ic3                      test result: ok. 6 passed; 0 failed
ui_string_hygiene                                    test result: ok. 2 passed; 0 failed
the_inspector_draws_only_kit_rows_w6                 test result: ok. 3 passed; 0 failed
the_inspector_bad_states_w0                          test result: ok. 6 passed; 0 failed
air_cut_labels_name_their_denominator_lh1            test result: ok. 1 passed; 0 failed
apply_contract_a3                                    test result: ok. 16 passed; 0 failed
feeds_charts_draw_lines_not_shading_g_chartlines     test result: ok. 4 passed; 0 failed
file_dialogs_run_off_the_frame_f218                  test result: ok. 3 passed; 0 failed
no_limit_reads_the_op_type_p29_last                  test result: ok. 2 passed; 0 failed
one_drill_family_predicate_f095                      test result: ok. 1 passed; 0 failed
panel_drafts_leave_egui_memory_ui09                  test result: ok. 3 passed; 0 failed
the_card_names_every_entry_rule_g10                  test result: ok. 4 passed; 0 failed
the_chipload_verdict_is_one_row_g_chipverdict        test result: ok. 12 passed; 0 failed
the_feeds_modal_holds_one_scope_dc5a                 test result: ok. 8 passed; 0 failed
the_speeds_apply_holds_the_cut_g_speedsonly          test result: ok. 5 passed; 0 failed
viz --lib (--test-threads 2)                         test result: ok. 754 passed; 0 failed; 2 ignored
clippy -p rs_cam_viz -p rs_cam_mcp --all-targets -D warnings: rc 0, no warning
rustfmt --edition 2024 --check: each changed file clean
```

The list of files that name a changed file includes `feeds_speeds.rs` too.
The `--lib` run did not hang; no rerun.

## Breaks

- The drawer header texts change (the table above). No automation id
  changes.
- `Details::count` is deleted. `Details::counted` replaces it. No shim.

## Deviations

- The lineage file is `src/ui/properties/lineage.rs`, not
  `src/ui/feeds/lineage.rs`.
- I updated doc comments in the owned files that quoted the old headers
  (`compare.rs`, `lineage.rs`, `sim_diagnostics.rs`,
  `selection_section.rs`, the p29_10 and k8 module docs).

## Open points

- `model_sim_panels.rs:507`: the design says "tail keeps 'k lost'". At
  HEAD this drawer has no tail. The lost count is only in the body line
  "n edits stored (k lost)". I added no tail. The lead decides if the
  header gets a "k lost" tail.
- `feeds_speeds.rs:222` keeps a stale comment, "the closed "Limits · n"
  drawer". The brief gives me only the `Details` site of that file, so I
  did not change it.
- `FIX_PLAN.md` text "170 limits, 16 over" (design 2.2) is not in my files.
  I did not change it.
- The lead takes the captures.

## Lead closure (2026-12-16)

- Reviewed by path. Lead edit: the stale comment at `feeds_speeds.rs:222`
  ("Limits · n") now reads "n limits".
- Lead gates: 114 viz test files green (every source-scan file plus the
  P2 files); viz `--lib` 754 passed; clippy on viz and mcp clean; release
  build from this tree.
- Capture at 1400 × 700 (dome fixture, toolpath 0, Passes, scrolled to the
  feeds card): `s5_p2_drawer_nouns.png` shows "23 recommended values" and
  "170 limits · 18 over".
- The `model_sim_panels.rs` "edits" drawer has no "k lost" tail at HEAD;
  the design table was wrong there. No tail is added.
