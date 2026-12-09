# Instruction file trim (18 files): report

Base: HEAD d5ace9489, 2026-12-10. Scope: documentation only. Limit: 4,000
characters (`wc -m`) for a folder file, 5,000 for a crate file (`rs_cam_mcp`,
`rs_cam_cli`, `rs_cam_core`).

## What I built

- 18 trimmed `CLAUDE.md` files (table below).
- 18 history files under `planning/folder_notes/`. Each history file holds
  the full original text of its folder file, section by section, unchanged,
  under one heading for each original section. Thus no text is lost. The
  originals are also saved under `~/.cache/rs_cam_simperf/claude_trim/*.orig.md`.
- Each trimmed file ends with one line: "History and reasons: `planning/folder_notes/<name>.md`."
- Check scripts in `~/.cache/rs_cam_simperf/claude_trim/`: `check.py`
  (rule 7), `mkhist.py` (the history file), `run.sh`, `names.py` (each
  snake_case name in a trimmed Sentries section is a test file, or `rg -w`
  finds it in the code).

## Table

| File | Before | After |
|---|---:|---:|
| `crates/rs_cam_viz/src/ui/properties/CLAUDE.md` | 13197 | 3963 |
| `crates/rs_cam_mcp/CLAUDE.md` (crate) | 9977 | 2757 |
| `crates/rs_cam_cli/CLAUDE.md` (crate) | 8825 | 4241 |
| `crates/rs_cam_core/src/ops/CLAUDE.md` | 8407 | 3996 |
| `crates/rs_cam_viz/src/ui/feeds/CLAUDE.md` | 7995 | 3967 |
| `crates/rs_cam_viz/src/app/CLAUDE.md` | 6762 | 3711 |
| `crates/rs_cam_viz/src/ui/CLAUDE.md` | 6346 | 3559 |
| `crates/rs_cam_core/src/machine/CLAUDE.md` | 6190 | 3990 |
| `crates/rs_cam_core/src/diagnostics/CLAUDE.md` | 6151 | 3745 |
| `crates/rs_cam_viz/src/ui/components/CLAUDE.md` | 5796 | 3660 |
| `crates/rs_cam_viz/src/controller/CLAUDE.md` | 5447 | 3667 |
| `crates/rs_cam_core/src/finish/CLAUDE.md` | 5355 | 3882 |
| `crates/rs_cam_viz/src/state/CLAUDE.md` | 5146 | 3519 |
| `crates/rs_cam_core/src/stock/CLAUDE.md` | 5112 | 3999 |
| `crates/rs_cam_core/CLAUDE.md` (crate) | 5013 | 4994 |
| `crates/rs_cam_core/src/tool/CLAUDE.md` | 4995 | 3902 |
| `crates/rs_cam_core/src/dexel_stock/CLAUDE.md` | 4883 | 3820 |
| `crates/rs_cam_viz/src/render/CLAUDE.md` | 4167 | 3381 |
| Total | 129764 | 70753 |

The byte sizes in the brief are larger than `wc -m` because of multi-byte
characters (`—`, `≤`, `Ø`).

## Where the work differs from the brief

- Rule 3 says "copy the moved text". I copied the WHOLE original into the
  history file, not only the moved parts. Reason: a full copy cannot lose a
  line, and the kept text is a short form, not a copy. As a result, the rule 7
  check (identifier in neither file) is empty by construction. To give the
  lead a useful measure, the check also lists the identifiers that left the
  LOADED file (count in the last table). Each of them is in the history file.
- The history file header names the "4,000-character trim" also for the
  three crate files (limit 5,000).

## Live rules that I did not fit

All 18 files reached the limit. No file stops above it. I kept every map
entry, every `--test` sentry name and the traps that a named sentry does not
hold. I moved to the history file these kinds of text, which a named sentry
or a doc comment holds:

- UI layout detail (row order on Passes, the header order, the issue stack
  layout, the heat-map colour ramp, the label placement order, the pick-mode
  click map in full). The sentries `the_inspector_draws_only_kit_rows_w6`,
  `one_place_per_diagnostic_w2b`, `every_limit_is_drawn_and_named_p5d`,
  `the_sim_chart_seeks_on_a_dot_p17`, `a_click_picks_the_drawn_item_p2_6`
  hold most of it.
- Op detail that its sentry holds: the Bore helix formula (`a_bore_cuts_the_stated_size_p6_6`),
  the Pocket slot-first feed (`a_pocket_feeds_its_slot_first_ring_unlifted_p23d`),
  the Project Curve pass details P35 F/G/H (their sentries), the Trace side rule
  (`trace_cuts_beside_an_open_path_p6_2`), the Chamfer STEP edge (R-C).
- `rs_cam_mcp`: the dated wire-change log (R2/Q7 to 2026-12-10 item C) left
  the loaded file whole. Each entry is a past change; the wire snapshot and
  `mcp_wire_surface_pin` hold the current shape.
- `rs_cam_cli`: D12 (an op whose tool does not state `centre_cutting` stops
  with the core reason), the `rough-score` intent order (FC0), the P30-2
  `run_modulation` `not_run` print, the P30-1 `emitted_feeds_under` header,
  the `variants` G-DEVMODEL `written: false` detail. These are core behaviour
  or output detail. If the lead wants D12 in the loaded file, it costs about
  150 characters; the file has 759 characters of room.
- `machine/`: the setting name `use_predicted_feed_in_gates`, the hobby
  default derivation detail, the P29-x deletion history.
- `ui/properties/`: R7b `Effects::picks_dropped_note`, the pinned Bottom Z
  note rule (`capabilities().floor_owner`), the `OpUiRow` row rule, the IC1
  60-character face rule detail. Their sentries stay on the list.

## Stale claims removed

None. I removed no claim as stale. Each dropped line is in its history file.
Spot checks: `toolpath_stress_test/agents/`, `shapeoko_xxl_ricky_tuned`,
`check_job_tool_facts`, `settle_feed_modulation`, `memory_budget::room`,
`MAX_SAFE_ENVELOPE_GRID_POINTS`, `ProjectSession::limit_rows` all exist
(`rg`).

## Corrections of form (not of claim)

- `ui/feeds`: the original `--lib _w3i _w3k` gives two filters on one
  `cargo test` line; the trimmed file lists `_w3i` and `_w3k` as two entries.
- `controller/`: the original names `run_book_runs_on_the_job_lane_runbook`
  with no flag. It is a lib module (`src/controller/tests/mod.rs:33`), so the
  trimmed file lists it under `--lib`.
- `ui/properties/`: `the_gui_reads_the_session_suggest_door_p29_9` is an
  integration test (`crates/rs_cam_viz/tests/`); it is now on the `--test`
  list. Some `--lib` entries are short filters (`_w3f`, `_gt4`, `_r7a`,
  `greys_refused_tools_r2`); the full names are in the history file.
- New map entries for files and folders that the original named only in
  prose or not at all: `consequence.rs` (diagnostics), `conformal_spiral/`
  (finish), `dexel_mesh_mc/` and `dexel_storage_tests.rs` (stock),
  `run_book.rs` (controller events), the `src/` file lists of `rs_cam_mcp`
  and `rs_cam_cli`.

## Check-script result for each file

| File | In neither file | Left the loaded file (in history) |
|---|---|---:|
| ui/properties | none | 132 |
| rs_cam_mcp | none | 159 |
| rs_cam_cli | none | 50 |
| ops | none | 49 |
| ui/feeds | none | 47 |
| app | none | 61 |
| ui | none | 23 |
| machine | none | 8 |
| diagnostics | none | 23 |
| ui/components | none | 32 |
| controller | none | 26 |
| finish | none | 22 |
| state | none | 25 |
| stock | none | 9 |
| rs_cam_core | none | 0 |
| tool | none | 14 |
| dexel_stock | none | 12 |
| render | none | 9 |

`names.py`: every snake_case name in the trimmed Sentries sections resolves
(a test file, or a test function or module), except two filters that match
a longer name: `greys_refused_tools_r2` (`the_tool_picker_greys_refused_tools_r2`)
and `the_six_cell_loops` (`the_six_cell_loops_write_the_bits_they_wrote_before_the_driver`).

## Sentries

- `scripts/cargo_lane.sh test -p rs_cam_core -q -j 4 --test folder_maps_name_real_files_f140`:
  `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- `scripts/cargo_lane.sh test -p rs_cam_viz -q -j 2 --test folder_maps_name_real_files_f140 -- --test-threads 2`:
  `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`

The core run included the files of the other agent as they were at that time.

## Open points

- The lead may prefer history files that hold only the moved parts. The
  full copy is lossless; a later pass can cut the kept lines out of it.
- The check measures identifiers, not prose meaning. A review by path of the
  invariant lines of `ui/properties`, `ops`, `machine` and `ui/feeds` (the
  largest cuts) is the best next check.
- `rs_cam_core/CLAUDE.md` is at 4,994 of 5,000. A new folder row needs a cut.
