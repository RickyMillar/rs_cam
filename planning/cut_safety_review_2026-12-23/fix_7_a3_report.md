# Row 7, stage S1 (A-3): the uncut pocket of 2D Adaptive, 2026-12-26

**State: built, no safety stop.** One proof point differs from the brief: the added seconds of `q50` are not the seconds of
the table (section 3). No commit. No golden is blessed. Base: HEAD `ea8a62946`, `cli_5d`, `g_5d`.
`D/` is `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/a3/`. Patch with the new file: `D/a3.patch`. All values are measured, except where the text says so.

## 1. What I built

**S1.1, the search.** The planner starts its first search at XY zero. The search stopped at 1.5 x the size of the region grid.

- `src/adaptive/material_grid.rs`: `find_nearest_material_where` makes one more scan, with no limit, when the scan at the limit finds nothing.
- `src/adaptive/search.rs`: the second copy of the search (`find_nearest_material_spread` and its helper) is gone.
  `nearest_material_off_endpoints` calls the one search with a `keep` rule.
- `src/adaptive/mod.rs`: three lib tests.

**S1.2, the finding.** `generate_adaptive` (`src/compute/execute/clearing_2d.rs`) records the area of a piece when all of these are true:
the cutter fits in the piece, the stock is full, and a level has no move. It counts the piece once. A rest level gives no finding.

- `src/compute/execute/findings.rs`: the type `UncutPiece`. It adds to `truncated_core_mm2`.
- `src/diagnostics/adapters/from_generation.rs`, `src/trace/narrate.rs`: the text of `geom.standing_material` is true for each cause.
- `src/compute/execute.rs`, `src/compute/toolpath_stats.rs`, `src/measurement.rs`, `src/adaptive/CLAUDE.md`: docs, the source of the number, the sentry name.
- New sentry: `tests/a_2d_adaptive_cuts_each_region_wherever_it_lies_g_adaptreach.rs`, 3 tests. It reads the emitted G-code and the swept area.

### Where the code differs from the design

1. The design replaces the last limit with infinity. I keep the scan at the limit and add the scan with no limit after it. The box
   of the scan is a square. A cell in its corner can be farther than a cell beside the box. So the form of the design can change the
   bytes of a job that was good. The lib test `a_cell_in_the_limited_box_stays_the_answer` pins this.
2. `toolpath_stats.rs` and `measurement.rs` are not in the file list of the design. The end of the message said "ring cascade
   residual". That is false for Adaptive. The number now has its own stage, `MeasurementStage::UncutAtGeneration`.
3. A lone far region does not say "Done" on the base code. It refuses with `GeneratedEmpty`. Only a job with a second, cut region is silent.
4. I have no advisor tool, so I made no advisor call.

## 2. The emitted programs

Exact replay: `D/r7`, a copy of `lead/cut/5d/r2.c` that also reads the wood over the floor. The program states XY from the stock
corner, so the block starts at 0,0 in each job. "Skin" is wood past the wall or past the corner arc of the bit.
The four corner radii are 5.37 mm2 in each pocket.

| Program | Wood over the floor before | After | Widest skin after | Rapids in wood, after |
|---|---|---|---|---|
| `q50`, 40 x 40 pocket | 15.56 mm2 | 15.56 mm2 | 0.325 mm | 0 |
| `q50`, 18 x 17 pocket | **306.00 of 306 mm2** | **7.19 mm2** | 0.225 mm | 0 (same program) |
| X30 / X100 | no program | 7.16 / 7.16 mm2 | 0.275 mm | 0 |
| X-80 | no program | 6.01 mm2 | 0.075 mm | 0 |
| Y30 / Y100 | no program | 7.01 / 7.01 mm2 | 0.325 mm | 0 |
| Y-80 | no program | 7.43 mm2 | 0.325 mm | 0 |
| X0, Y0 | 7.38 mm2 | 7.38 mm2 | 0.275 mm | 0 |

- **A skin stays at the wall, so "no wood apart from the corner radius" is not exactly true.** It is not from this stage. The base
  code leaves the same skin (up to 0.375 mm) in each pocket that it cuts. I ran 13 near places: base and new programs are byte-equal.
- No program cuts below the floor.
- `q50` after = `q50` before, plus one block of 450 lines (the small pocket), plus the move count in one feeds comment.
- The same two pockets moved by -20 and +20 mm: the small pocket was lost before and is cut now. Moved by -45: byte-equal.

**S1.1 out, S1.2 in** (`D/cli_noS11`, `D/pos_noS11/`): the motion of `q50` is the base motion, and both surfaces name the loss.

- G-code line 8: `(WARNING Part geom.standing_material op0 pocket: Material left uncut inside)`
- App findings: "306 mm² of material is left UNCUT inside the area: the toolpath ended before it covered all of the area. ..."

With S1.1 in, `q50` and the moved places give no such finding.

## 3. Seconds (`nc-time`, default preset, one timer for both sides)

| Job | Before | After | Table of the design |
|---|---|---|---|
| `q50` | 2m05s | **6m50s** | 4m20s |
| 18 x 17 at X30 | no program | 2m39s | 4m41s |
| X100 / X-80 | no program | 2m39s / 2m40s | |
| Y30 / Y100 / Y-80 | no program | 2m35s / 2m31s / 2m26s | |
| X0, Y0 | 4m41s | 4m41s | 4m41s |
| `q50` moved by -45 mm | 4m20s | 4m20s | 4m20s, the source of the table |
| `q50` moved by -20 / +20 mm | 1m38s / 1m40s | 4m17s / 4m19s | |
| 22 gate programs | 16019 s | 16019 s | |

- The 4m45s that `q50` gets is all in the block of the small pocket. No other line moves.
- The table read other places. The time of one 18 x 17 pocket depends on its place, on the base code also: 0m29s at (5,5), 2m31s at
  (5,0), 4m49s at (12,0). The cause is the number of short plunges near the walls: 4 at (5,5), 35 at X30, 64 at X0. Each one goes up to the safe Z.
- So the added time cuts wood that stayed before, but most of it is plunge and retract motion. See open point 1.

## 4. Injections

Each file came back from a copy outside the repository, and `cmp` found no difference.

| Injection | Result |
|---|---|
| 1. The limit back, S1.2 in | `test result: FAILED. 1 passed; 2 failed` : both cut claims are red, and the finding claim is green |
| 2. The limit back, the finding out | `test result: FAILED. 0 passed; 3 failed` |
| 3. `keep` ignored | `test result: FAILED. 2 passed; 1 failed` : `the_endpoint_search_keeps_off_the_endpoints` |

Base code: an earlier form of the sentry gave `test result: FAILED. 0 passed; 3 failed`. After that run I changed two reads:
the tolerance of 0.1 mm at the wall, and a plunge that ends at the floor now counts as cut. I did not run the last form on the base
source. Injection 2 puts back the two faults of the base code and gives the same red.

## 5. Gates

| Gate | Result line |
|---|---|
| 22 gate programs, `cmp` with `g_5d` | 22 equal of 22 |
| opgolden, before and after | red before and after with the same 173 lines; the 178 dumped programs are byte-equal |
| New sentry | `ok. 3 passed; 0 failed; 0 ignored` |
| `a_pocket_reports_an_uncut_core_g_ringdrop` | `ok. 6 passed; 0 failed` |
| `adaptive_property_harness` | `ok. 1 passed; 0 failed; 1 ignored` |
| `each_warning_reaches_the_program_g_headerwarn` | `ok. 15 passed; 0 failed` |
| `standing_material_channel_am9` | `ok. 4 passed; 0 failed` |
| `a_core_tool_goes_down_only_beside_its_core_g_coredescent` | `ok. 23 passed; 0 failed` |
| `a_link_feeds_only_within_the_pass_load_g_adaptlinkload` | `ok. 1 passed; 0 failed; 1 ignored` |
| `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift` | `ok. 1 passed; 0 failed; 1 ignored` |
| `adaptive_keeps_its_planner_order_g_adaptorder` | `ok. 1 passed; 0 failed; 1 ignored` |
| `contour_spiral_gcode_validity_phase0` | `ok. 3 passed; 0 failed; 1 ignored` |
| `folder_maps_name_real_files_f140` | `ok. 4 passed; 0 failed` |
| `adaptive_plans_every_inset_piece_g_adaptpieces` | `FAILED. 4 passed; 1 failed`, known red, the values of `triage.md` (3 cells, worst 1.5 mm) |
| `a_clearing_cut_holds_the_pass_load_g_adaptpassload` | `FAILED. 1 passed; 1 failed; 9 ignored`, known red, the values of `triage.md` (0 of 15766, peak 0.5000) |
| `adaptive3d_emission_byte_parity` | `FAILED. 1 passed; 5 failed`, known red, the move counts of `onepass5/b16f/t_0.log` |
| core `--lib` | `FAILED. 3056 passed; 8 failed; 15 ignored`, the 8 names of `16k/lib22.log` |
| viz `--lib` | `ok. 778 passed; 0 failed; 3 ignored` |
| mcp | `ok. 43 passed; 0 failed` |
| cli | all 23 binaries `ok` (88 passed in the first), 0 failed |
| clippy core (3 features), viz, cli, mcp, `-D warnings` | clean |
| `rustfmt --check`, each changed file | clean |

I did not run the known reds on the base source in this session. The comparison is with `triage.md` and with earlier logs.

## 6. Moved values and texts

No expected value of a test moves. Three texts move:

- The message of `geom.standing_material`: "the rings of the toolpath ended before they covered it. The part has a raised island
  there" is now "the toolpath ended before it covered all of the area. The part has raised material there". The advice names Pocket,
  Scallop, and a second operation.
- The end of that message: the stage is "measured at generation (area with no cut)", with a new note on the area.
- The narration line: "the ring cascade ended before its rings covered the region" is now "the toolpath ended before it covered all of the region".

Break: none in an API or a file format. The ids, the title and the G-code warning line stay.

## 7. What I did NOT run

- The core full gate, a benchmark, and the GUI.
- The simulation of the app as a proof of the cut. The proof is the exact replay of the emitted program.
- The board jobs (163) and the sets E1 and E2 of row 22.
- A job that raises the new finding with S1.1 in. I know none, so only the injection shows the finding.

## 8. Open points

1. **The plunge chain at the walls.** A small 2D Adaptive pocket can use 35 to 65 short plunges, each with a full retract. It costs up to
   4 minutes in an 18 x 17 mm pocket and depends only on the place of the pocket. It is on the base code. It is worth its own row.
2. The skin at the wall, up to 0.375 mm, on the base code also. The operation has no finishing pass that removes it.
3. `src/ops/pocket.rs:100` says "The G-code header does not name that finding". That is false now. The file is not mine, so I did not change it.

## 9. Replay program

The lead corrected the path of the replay: `lead/cut/5d/r2.c`. `D/r7` is a copy of that file, so the numbers of section 2 stay. The later
version `lead/cut/16k/r3.c` differs only in the grid: it is larger, and its origin follows the block. I ran an unchanged copy (`D/r3`) on
`q50`, on its 3 moved forms, and on the 27 programs of the 18 x 17 pocket: 0 rapids in wood in each one. The replay skips arc moves, and these programs have none.
