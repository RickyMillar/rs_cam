# Row 21, stage S1: `export.not_simulated` (report, 2026-12-27)

State: S1.1 (engine), `cli job`, S1.2 (old tests), S1.3 (web), the sentry and the docs are done. Nothing is committed.
The first report stopped at a stop rule; the lead then ruled on each test and on the text (2026-12-27).

## 1. The text

| Place | Text |
|---|---|
| G-code, one op | `(WARNING Machine export.not_simulated <toolpath>: Not simulated: rapids, holder and loads not checked)` |
| G-code, more ops | The same line one time. The label is `<first toolpath> and N more`. |
| Screen (stderr, MCP, GUI report) | The same words without the brackets, then ` — N of M toolpaths have no current simulation. Rapid moves, the holder and the cutting loads are not checked.` (`1 of M toolpaths has` for one op). ` The feed caps did not run.` follows when a feed cap waits for the simulation. |
| Browser, export dialog | `<toolpath>: Not simulated: rapids, holder and loads not checked`. For more ops in one file: the detail sentence. |

The four `load.*.unmodeled` rows with the reason `SimulationRequired` or `StaleSimulation` go. A row with each other
reason stays.

## 2. Differences from the design

1. The face is `Not simulated: rapids, holder and loads not checked`. The design has `Not simulated: collisions and loads
   not checked`. The lead confirmed the new text.
2. The fold of equal rows: a second finding of the same id and toolpath adds its detail with `; `. When one detail holds
   the other, the longer text stands alone. Thus the detail of a row such as `tool.flute_overreach` can be the longer of
   two texts. Its header line does not change.
3. Web: the dialog had its own sentence for the simulation and for the ops that are not in the files. Both go: the engine
   rows say the same. The limit of 6 lines goes too, so the dialog shows each warning.

## 3. Proof: only comments change

- 21 programs, base `cli_r5l` against the final code (`speed_gate.py make`, `cmp.py`): equal code lines in each one.
  11 have no simulation: the four old lines go, the new line comes. 10 have a fresh simulation: no difference at all.
- `cli job fixtures/demo_job.toml`: 2,866 code lines, equal. One new comment.
- Golden `g_opgolden`: the only changed field against the base log of 2026-12-27 22:26 is `gcode_hash` (272 -> 295 values;
  the 206 other values are equal). The hash reads the comments.
- Code lines of the 89 golden programs, without comments, against the dump `cut/a3/opg_after` of 2026-12-26: 48 are
  equal, and each of the 48 differs in comments. The other 41 differ in code. That dump is older than rows 29, 30, 5l and
  36, so it is not a base for them. I made no dump of the current base, because it needs a build of the old source.
- Not made: the wanaka project of the speed gate (large).

## 4. Sentry and injections

`a_program_with_no_simulation_says_so_g_notsim`: 9 passed. Four injections on the final fold, each red, each file restored:

| Injection | Red |
|---|---|
| The list of ops is always empty | 5 |
| The skip does not test the op | 1 (`a_fresh_op_with_a_lost_reason_keeps_its_rows_g_notsim`) |
| No skip of the old rows | 3 |
| `push` in place of the fold | 1 (`two_groups_over_one_limit_print_one_line_g_notsim`) |

"A load has no model although the simulation is current" had no test. New test in the sentry:
`a_load_with_no_model_warns_under_a_current_simulation_g_notsim`.

## 5. Tests

| Set | Result |
|---|---|
| core `--lib diagnostics gcode session`, final code | 416 passed, 0 failed |
| core `--lib`, whole, before the test edits (same engine code) | 3088 passed, 8 failed: the 8 of `triage.md` |
| viz `--lib`, final code | 778 passed, 0 failed |
| the edited core files and the sentry | `k6` 2 passed, 1 failed (ruled, below); `d47` 1, `f067` 4, sentry 9 passed |
| viz, 9 export and readiness files | 1 failed: `readiness_paints_one_row_per_limit_g_readylimits` (known) |
| cli, mcp | all green |
| core, 8 other files of `core.sh` with `command_registry_completeness` | all green |
| core, 31 more files that use an export door | red: `g_opgolden`, and `k5_centrecut` (11.25 mm2, known, row 41) |
| web | type check: no error. 7 tests passed |
| `rustfmt --check` of each changed Rust file | no difference |

### Changed expectations

| Test | Old value | New value | Reason |
|---|---|---|---|
| viz `smoke.rs`, `controller_save_open_and_export_smoke` | an id that ends in `.unmodeled` | `export.not_simulated` | The test does not simulate. Section 11 |
| core `k6::a_clean_job_writes_no_warning_line_k6` | no warning, with no simulation and an empty load report | no warning, with a current simulation and the real load report | A clean job has a current simulation. The simulation gives no other row |
| core `k6::a_job_with_each_finding_exports_and_names_it_k6` | each label is one toolpath name | the same; `export.not_simulated` alone can have `Inverted and 2 more` with a null id | One row for the three ops |
| core `f067::an_unmodelled_load_warns_and_the_header_names_it_k6` | one or more `.unmodeled` rows, each in the header, no override in the text | exactly one `export.not_simulated`. The header and override checks now read every warning | The test does not simulate |
| core `d47::a_skipped_op_does_not_stale_the_export` | part 3: stale load rows that name op 0 only | exactly one `export.not_simulated` with the id of op 0. Parts 1 and 2 also refuse this row | The new row replaces the stale rows. Without the second change, parts 1 and 2 test nothing |
| core `diagnostics/tests.rs`, `every_former_refusal_warns_k6` | no row for the new id | `export.not_simulated`, Machine | The new id |

### Not changed, and red

- `k6::a_ramp_that_rubs_is_red_in_the_drawer_and_writes_no_export_warning_k6`: belongs to the green work (1342 -> 2100
  mm/min, `ab2d7d13d`). It now ALSO needs the row `export.not_simulated` in front of the feed row, or a simulation.
- `g_opgolden::every_op_keeps_its_toolpath`: nothing blessed. The lead decides the comment question in the green work.

### Did not run

The whole viz crate and clippy (the lead runs them), the heavy core tests, and the core files that use no export door.

## 6. Effects on other surfaces

- The project verdict with no simulation has one row, not four for each op.
- The run book shows a row of more ops under "Known warnings in the files", and on no op line.
- `cli job` prints the line for each program. `simulate = true` there only cuts a preview, so the line is true.
- `sweep` prints the line on stderr for each program.
- After a fresh simulation, an op that touches no wood keeps rows such as `Chipload not measured`.

## 7. Breaks

A reader that looks for `load.*.unmodeled` to find "no simulation" must read `export.not_simulated`. `cli job` files get
one more comment line.

## 8. Notes

- Docs: `diagnostics/CLAUDE.md`, `gcode/CLAUDE.md` (both under 4,000 characters) and `FEATURE_CATALOG.md`.
- The agent instructions ask for one advisor call. I have no advisor tool, so no advisor read the plan.

Pictures: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/w1/shots/no_simulation.png` (no current simulation),
`fresh.png` (each op simulated, no new line).

## Lead check, 2026-12-28

- clippy 0, fmt 0, demo job 0. cli 130 and mcp 43 passed. viz 1787 passed, 3 known reds. Core `--lib`: the 8 known reds.
- 115 named core tests: only known reds. `g_restlevels` is one of them (`triage.md`, the same value of 14.44 mm).
- 22 gate programs against `c8935bac8`: 11 differ in comments, 0 differ in a code line. This is the lead's own compare, without
  comments.
