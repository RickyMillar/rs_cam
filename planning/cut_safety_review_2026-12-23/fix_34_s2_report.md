# Row 34, stage 2: a caution for thin, tall wood that stays

Base: `4e96cd684` plus the uncommitted repair of row 43. Nothing is committed and nothing is blessed. No move, feed or rpm
changes, and no door refuses to generate or export.

## What the operator sees

Id `project.thin_wood_stays` (Danger Part), one finding for each setup. A gate program (`zigzag_wave`):

> Setup 'S1': 1 place of thin, tall wood stays after 'op0 pocket' (more than 1.5 mm tall, less than 2 mm wide). The wood can
> break or vibrate. The tallest, in the G-code frame: 4.7 mm tall, 0.6 mm wide, 0.8 mm2 at X71.4 Y104.4 Z-0.3.

With more places the text gives the ten tallest, then "and 143 more". The program header has the short line only:
`(WARNING Part project.thin_wood_stays S1: Thin, tall wood stays)`.

A cell over 0.5 mm gives a note, and no header line:

> Setup 'Setup 1': thin, tall wood: NOT MEASURED: wood less than 2 mm wide is too narrow for the 1.00 mm cell; a cell of
> 0.50 mm or less shows it.

## What I built

- `stock/standing_islands.rs`: `measure_thin_wood`, the one measure. It opens the stock tops with a disc of radius 1 mm and
  groups the cells that stand more than 1.5 mm over the opened tops (4-connected). The opening uses a sliding minimum.
  `the_sliding_opening_is_the_direct_opening_row34` proves that it equals the direct opening on random data.
- `compute/simulate.rs`: the simulation measures the last stock of each setup and stores `SimulationResult.thin_wood`.
- `stock/sim_triage.rs`: `thin_wood_diagnostic`, the one text. `ProjectSession::thin_wood_findings` gives it to the verdict,
  the header and the triage. The GUI Warnings tab, MCP, the CLI and the browser page read these.
- The GUI measures on the worker thread, before it drops its stocks.
- Browser: no new source. `web/tests.rs` posts `/api/tool/get_diagnostics` and reads one NOT MEASURED advisory with a setup
  scope. The type check of `web/` ends with 0.

## Where the code differs from the design

1. **The area limit (open decision 1).** The design has `(1 - PI/4) r^2` = 0.215 mm2, the exact corner of wide wood. On the
   raster a corner counts more: 0.40 mm2 on the axes and up to 0.60 mm2 when it is turned, at a cell of 0.2 mm. With 0.215
   the four corners of the plain block after "bulk" are four false places. The code adds half a cell diagonal along the
   edge of the area: `(1 - PI/4) r^2 + (2 + PI/2) r cell sqrt(2)/2` = 0.720 mm2 at 0.2 mm. 4000 random turns and offsets,
   cells 0.05 to 0.5 mm, give at most 0.914 of this bound. The cost: real places from 0.5 to 0.72 mm2 are not named.
2. **The reading is in the run record**, not in a GUI memo. The GUI session keeps no checkpoint, and the header reads only
   the session. The text names the last operation that the run cut, so a run of a part of the job is also correct.
3. **The setup is part of the finding key.** The old key was id and operation, so two setups gave one finding. New fields:
   `ExportWarning.setup_id`, `VerdictFinding.setup`, `DedupKey.setup_id`. No other finding has a setup scope today.
4. **The NOT MEASURED note** has the state `NotApplicable`. It is an advisory, it comes first, and the advisory cap does not
   hide it. This rule reads the new id only.
5. An extra outcome `NoStock` exists. A reading has no `cell_mm` field; the not-measurable outcome holds the cell.
6. I have no advisor tool, so that call of my agent rules did not run.

## Counts against the lead

The lead's snapshots, cell 0.2 mm. The core measure at three area limits:

| Stock after | 0.215 mm2: lead | core | 0.5 mm2: lead | core | 0.720 mm2 (the code) |
|---|---|---|---|---|---|
| bulk | - | 4 | - | 0 | 0 |
| rest6 | 12 | 14 | 5 | 5 | 3 |
| river | 307 | 299 | 185 | 185 | 153 |
| 2mm | 324 | 316 | 198 | 197 | 160 |
| V | - | 664 | - | 440 | 354 |

Two causes explain the differences. The lead groups diagonal cells also (8-connected) and mirrors the stock at the grid edge.
The code groups 4-connected cells and has air outside the grid, so it counts the block corners at 0.215. With the lead's
two choices my separate Python script gives the lead's numbers.

Tallest at 0.720 mm2: rest6 4.9 mm; river 7.4 mm tall, 1.4 mm wide, 15.0 mm2; 2mm and V 7.5 mm tall, 0.9 mm wide.

## Time and memory

- The measure alone, 2000 x 3050 cells (400 x 610 mm at 0.2 mm), in the test build: 1.1 to 1.2 s. The stop rule is 2 s.
- The full CLI `project` run (`release-fast`), the same stock size, three runs each: before 0.64 to 0.74 s, after 0.74 to
  0.79 s. The processor time grows from about 1.4 s to 2.9 s, on more than one core.
- Memory: three `f32` for each column, 73 MB for that grid, by calculation. The peak of the process does not move (438 MB
  before and after), because the simulation has a higher peak before the measure.

## Gate programs

21 programs against `g_w46`: the motion lines of all 21 are equal. 18 are equal byte for byte, `rivmap100_live_0925` included.
Three get the new line, with one place each:

| Program | Tallest | Area, measure | Area, exact |
|---|---|---|---|
| `zigzag_star` | 4.5 mm tall, 0.6 mm wide, X61.4 Y38.8 | 0.7 mm2 | 0.55 mm2 |
| `zigzag_wave` | 4.7 mm tall, 0.6 mm wide, X71.4 Y104.4 | 0.8 mm2 | 0.58 mm2 |
| `zigzag_dense` | as `zigzag_wave` (the same outline) | 0.8 mm2 | not computed |

I cut the emitted moves on a 0.02 mm grid for the first two. The wood is there: a sharp tip between two zigzag passes, at the
wall, about 1.3 mm long and 5 mm tall. So the line is true and I did not stop. But the tip is small, it stands on wide
wood, and its area is near the limit (open decision 2).

The other seven of the ten `project` programs have a simulation and no such wood. The 11 programs of `cli run` (8 STL, 3
profile) never simulate (`rs_cam_cli/src/run.rs:250`), so they prove only that the program did not change. **The 22nd program, `base`, did not run**: it loads the Wanaka models.

## Injections, on the final product code

Each file is restored from a copy and `cmp` finds no difference.

| # | Injection | Red |
|---|---|---|
| 4 | Disc radius 0 | 5 of 6 unit, 2 of 3 sentry |
| 5 | No area limit | 2 of 6 unit, 2 of 3 sentry |
| 6 | No "not measurable" case | 1 of 6 unit, 1 of 3 sentry |
| 7a | The header key without the setup | 1 of 3 sentry |
| 7b | The verdict key without the setup | 1 of 3 sentry |
| 7c | The triage key without the setup | 1 of 3 sentry |
| 7d | The cap can hide the note | 1 of 6 unit |
| 7e | The note does not come first | 1 of 6 unit |
| 8a | The GUI view does not get the reading | 1 viz |
| 8b | The GUI session does not get the reading | 1 viz |
| 8c | The GUI cache key without the reading | 1 viz |

7d and 8c were green at first. The tests were weak, not the code. 7d now has more setups than the cap. 8c now changes only the
list between two reads. Both are red after that change. After injections 4 to 6 only a doc comment changed in
`standing_islands.rs`.

## Tests

| Run | Result |
|---|---|
| `thin_wood_that_stays_is_named_per_setup_row34` | 3 passed |
| core `--lib` | 3097 passed, 8 failed: the 8 names of `triage.md` |
| 18 more core files | all passed, but 1 test of `a_job_with_each_finding_exports_and_names_it_k6` (known: 1342 to 2100 mm/min) |
| `every_op_keeps_its_toolpath_g_opgolden` | 1 passed, 1 failed (295 changes, the count of the base) |
| viz `--lib` | 792 passed, 0 failed |
| viz `--lib --features web row34` | 2 passed |
| 5 viz files (`f189`, `k6`, `wp19`, `q6`, `runbook`) | 2, 3, 4, 2, 2 passed |
| mcp, cli | 43 and 130 passed |
| workspace clippy; viz clippy with `web` | 0; 0 |
| rustfmt check of each changed file; `tsc` | 0; 0 |
| `tree.sha` of row 43 | 10 of 10 OK |

After the core `--lib` run I changed one test body in `sim_triage.rs` for clippy. The `row34` and `sim_triage` unit tests are
green after it (6 and 24 passed).

Golden programs: I dumped each program of `g_opgolden`. None holds the new line, so no golden hash moves for it.

Changed expectations of old tests: none. Old tests that build these structs by hand got the new field. Two old tests also
compare the new field (`r1`, `mor`).

Not run: the core full gate, the other viz integration tests, the GUI, a real browser, `base`.

## Breaks

New public fields: `SimulationResult.thin_wood`, `ProjectEvidence.thin_wood`, `ExportWarning.setup_id`,
`VerdictFinding.setup`, `DedupKey.setup_id`. `DedupKey.setup_id` is absent from the JSON when it is empty.

## Open decisions for the lead

1. The area limit: 0.720 mm2 (the code), or a lower limit that can name a plain corner.
2. The zigzag tips: name them, as now, or give a tip on wide wood its own rule. I recommend that it stays. A rule needs a
   derived limit, and the repository has none.

## Files

- Core: `compute/simulate.rs`, `diagnostics/{ids,presentation}.rs`, `diagnostics/CLAUDE.md`, `gcode/mod.rs`, `session/{mod,verdict,
  diagnostics_types}.rs`, `session/compute/{diagnostics,export,tests}.rs`, `stock/{sim_triage,standing_islands}.rs`,
  `stock/CLAUDE.md`.
- Core tests: new `thin_wood_that_stays_is_named_per_setup_row34.rs`; edited `d7`, `mor`, `r1`, `adopt_simulation_stores_prior_stocks`,
  `dep1`, `wp18`, `w0b`, `wp17`, `f040`.
- Viz: `controller/events/{compute,simulation}.rs`, `state/simulation.rs`, `state/simulation/{issue_triage,playback_state,tests}.rs`,
  `web/tests.rs`, 10 files in `controller/tests/`, `tests/the_warnings_tab_reads_every_triage_class_f189.rs`.
- `FEATURE_CATALOG.md` and this report.

## Lead check, 2026-12-28

- Full check: clippy 0, fmt 0, demo job 0, 179 named core tests, viz 1801, cli 130, mcp 43. All 22 gate programs, `base` included,
  have equal motion. The three zigzag programs get the new line.
- One new red, repaired: the stock map had lost the name `dexel_storage_tests.rs` (`folder_maps_name_real_files_f140`, 4 passed).
- At 0.5 mm2 the counts are 5, 185 and 197, against 5, 185 and 198 of the lead's own method.
- Rulings: (1) keep the limit with the raster term (0.720 mm2 at 0.2 mm). A false place on a plain block costs more trust than
  the smallest strips are worth. (2) The zigzag tips keep their line: the wood is there.
- The one-line summary puts a Part danger before a Tool danger (ruling R-A). So in the zigzag jobs it now names the thin wood and not
  the safe envelope. The count, the list and the header hold both. Row 49.
