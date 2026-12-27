# Row 6c, stage S2: the session holds the holder check (report, 2026-12-28)

State: done on HEAD `93ffa3d58` plus the row 43 tree. Nothing is committed. No stop rule is hit. No advisor tool existed in
this session, so I made no advisor call.

**Row 45 is in the same tree.** It repairs the frame defect of section 7. Its section is at the end of this file. Sections 1 to 6
and 8 to 10 describe S2 before row 45.

## 1. What is built

- `session/holder_checks.rs` (new): `HolderCheckStamp`, `HolderCheckOutcome`, one record per op, one store count.
- `Command::AdoptHolderCheck { toolpath, stamp, outcome }` is the one store. A stale stamp gives
  `SessionError::StaleHolderCheck`. The caller takes the stamp at submit.
- `run_holder_checks(&cancel)` is the batch act. The CLI `project`, `variants` and `rough_score` call it before they read.
- `holder_checks_with_stock`, `session_evidence`, `diagnostics`, `triage` and `batch_verdict_report` have no holder
  parameter. They run no sweep. The export runs no sweep.
- `GuiConfirm` accepts `Measured(n > 0)`. `Failed` gives `project.holder_check_failed`. `ExportKey` has the store count.
- GUI and MCP: the drain of the holder lane stores the answer. The browser uses the MCP door and the same export.

### The text

| Place | Text |
|---|---|
| G-code line | `WARNING <danger> project.holder_collision <toolpath>: Holder hits the stock` |
| Detail (pre-flight, verdict) | `Toolpath '<name>': N holder contact(s)`, then `, M on an obstacle`, then `, K on the stock box` |
| G-code line of a check that stopped | `WARNING <danger> project.holder_check_failed <toolpath>: Holder check failed` |

The faces are the old ones. The G-code line of each id prints only the face, so the counts are not in the program.

## 2. The inputs of `collision_check_with_index` and the stamp parts

| Input | Stamp part |
|---|---|
| the dressed path | `moves` (`Weak` of the `Arc`; a feed modulation changes feeds only and keeps it) |
| the model mesh | `model` (`ModelKey` of `model_id`) |
| cutter, shank, holder, stick-out | `tool` (the whole `ToolConfig`, by value, without `size_units`: display only) |
| the obstacles of the setup | `obstacles` (by value) |
| the models that an obstacle names | `obstacle_models` (`ModelKey` of each) |
| the stock box of the setup | `stock_box` |
| the join start of the shoe plan | `join` (`JoinStart`) |
| the machine head and the resolved shoe | `head` (`HeadFit`) |
| `cancel`, `prebuilt_index` | none: they are not project inputs |

The design did not name the join, the shoe and the obstacle models. I added the three parts, so no input is without a part.
With a shoe, one compare builds a shoe plan; the stamp compares `head` last for this reason.

## 3. Differences from the design

1. The outcome has a third count, `stock_box`. With no simulation, the row states these hits too.
2. When a fresh simulation answers for the op, the row leaves out the obstacle hits and the stock box hits.
3. An error and a cancel in the batch sweep store `Failed`. In the GUI, a cancel stores nothing and an error stores `Failed`.
4. The GUI does not store an answer whose toolpath is not the toolpath of the stamp.
5. Undo keeps the records of the live session. The stamp decides if they still answer.
6. The registry row says `cli: Skip` with the reason "the CLI checks through run_holder_checks, which stores each answer
   itself". Precedent: `AdoptSimulation`. My first text (`Reached`) made `production_writes_go_through_apply_wp15a` red.
7. The five viz tests are a module in `controller/holder_clearance_scope_g_holderscope.rs`, not a new file.
   `effects_are_stamped_wp19` permits 50 test files, and the tree has 50. Each earlier stage raised the limit by one for a new
   file. The design does not name that change, so I did not make it. A copy of the separate file is in the scratch folder
   (`viz_holderheld_separate.rs`), if you prefer it with a limit of 51.
8. `wp19` also refused my first drain code (it dropped the `Effects`). The drain now uses `apply_quietly`.

## 4. Injections (final code, core sentry, each file restored and equal by `cmp`)

| Injection | Red test | Reading |
|---|---|---|
| 1. `GuiConfirm` accepts only the stock answer | `a_mesh_strike_is_in_the_header_with_no_simulation` | 0 rows, 1 expected |
| 2. The stamp ignores the tool | `a_longer_stickout_makes_the_op_not_checked`, `a_late_answer_is_refused` | 799 hits, `None` expected; the store accepts the late answer |
| 3. No store count in `ExportKey` | `a_mesh_strike_is_in_the_header_with_no_simulation` | 0 rows, 1 expected |
| 4. `Failed` reads as 0 hits | `a_failed_check_is_named` | 0 rows, 1 expected |

I ran the injections on the core sentry only, not on the viz twin. The viz twin (GUI door and MCP door) is green on the final
code. The CLI is a binary crate: the core sentry makes its two calls (`run_holder_checks`, then `export_gcode_checked`), and
`g_colfail` holds the order of the calls in its source. I ran no CLI job that has a strike.

## 5. G-code

`speed_gate.py make` with the final CLI against `g_cp43`: 21 programs. All 21 have the same code lines and the same comment
lines. There is no new line, so a clean check adds none. The 22nd program (`base.nc`) comes from the user's own project. I did
not open it, so I did not compare it.

## 6. Tests

| Run | `test result:` |
|---|---|
| core sentry `g_holderheld` | ok. 4 passed |
| core `g_colfail`, `p22_0c`, `s1c`, `wp15a`, `wp15b`, registry, `g_headerwarn`, `g_notsim` (with the sentry, 9 targets) | ok, 52 passed, 0 failed |
| core `--lib session diagnostics` | ok. 278 passed; 0 failed; 1 ignored |
| 18 core targets that read `diagnostics()` or `triage()` | ok, 0 failed; 6 tests are ignored in the tree (`swept_wanaka_ab_s1` and `classification_columns_ab_m3` run none) |
| core source scans (17 targets, plus the sentry and the registry) | 1 failed: `no_product_file_names_a_test_door` (in `triage.md`) |
| cli, all | ok, 0 failed (88 unit tests, 22 integration targets) |
| viz `--lib` | ok. 783 passed; 0 failed; 3 ignored |
| viz integration, 8 named targets | 1 failed: `readiness_paints_one_row_per_limit_g_readylimits` (in `triage.md`) |
| viz integration, 12 more targets | 3 failed, all from my change; repaired (section 3, items 6 to 8), then green |
| viz source scans, 36 targets | 1 failed: `no_surface_matches_a_limit_p29_10` (in `triage.md`; `web/load.rs`) |
| mcp | ok. 43 passed |
| web `tsc --noEmit`; `cargo check -p rs_cam_viz --features web` | rc 0; rc 0 |
| clippy (workspace, all targets, three features, `-D warnings`) | rc 0 |
| rustfmt `--check` on my files | clean |
| `sha256sum -c tree.sha` (row 43) | 10 of 10 OK |

Not run: the core full gate, the `heavy-tests` targets, the other viz integration targets, the GUI itself.

### Expectations that moved

No golden and no number moved. These tests read a new source:

| Test | Old | New |
|---|---|---|
| core `the_collision_sweep_runs_once_perf6` | `diagnostics()` with no sweep before it equals the diagnostics of the sweep | before the sweep each `collision_count` is `None`; after it, the count is the count of the sweep |
| cli `g_colfail` (source order) | the CLI passes `holder_counts` to `batch_verdict_report` | `run_holder_checks` comes before each reader |
| wp15a and wp15b lists | no row | `run_holder_checks` added: a compute door that writes through `apply` |
| viz fixtures (`results_parity_tests`, `g_rapidframe`, `state/simulation/tests`) | the test writes the GUI report by hand | the test stores one hit in the session; the expected values are the same |

The perf6 change follows from the design (`diagnostics()` starts no check). The design does not name that test.

## 7. FINDING: the mesh check gives false silence on a turned or flipped setup (repaired by row 45)

`collision_check_with_index` (`session/compute/diagnostics.rs`) and the GUI `holder_check_target`
(`controller/events/simulation.rs`) compare the path in the setup frame with the RAW model mesh. I measured this with a
temporary test on the step fixture, 30 mm stick-out (the test file is removed):

| Setup | Hits of the check | Hits with the mesh in the setup frame |
|---|---|---|
| Top, 0 degrees | 799 | the same frame |
| Top, 180 degrees | **0** | 800 |
| Bottom, 0 degrees | **0** | 129 |

The defect is older than S2. But S2 now keeps this 0 as a clean answer. A clean mesh check of such a setup is not proof.
Proposed repair: both doors use the mesh in the setup frame (`setup_mesh`, `geom_cache::cached_transform`). I recommend this
as the next row, before a user relies on the header.

## 8. Breaks

- `triage_with_holder_collisions`, `diagnostics_with_holder_collisions` and `holder_collision_counts_of` are gone.
  `holder_collision_sweep` is `pub(crate)` now. `batch_verdict_report`, `session_evidence` and `holder_checks_with_stock` take no
  holder list.
- `diagnostics()` and `triage()` give no holder count until a caller runs `run_holder_checks` or stores a check.
- GUI: `checks.holder_collision_count` and `holder_collision_counts_by_tp` are gone. A strike that is out of date no longer
  asks for the export click: the click reads the export rows only.
- GUI and MCP: a checked op with no hit reads `collision_count: 0`. It read `null`.

## 9. Open points for the lead

1. The frame defect of section 7.
2. `export.not_simulated` says "holder" also when the session holds a current check of the op. Proposal: when each op of the
   row has a current holder check, the face is `Not simulated: rapids and loads not checked`. Else the text stays.
3. The face `Holder hits the stock` is not exact for a hit on the model or on an obstacle. Proposal: `Holder strike`. This
   moves pins.
4. `cli run` and `cli job` run no holder check, so their header has no holder strike.
5. After a simulation Reset, the readiness row reads "Not checked" and the header still has the valid record.

## 10. Files

Outside the edit list of the design: core `session/{mod,project_file,undo_snapshot,diagnostics_types}.rs`,
`session/compute/{tests,toolpath_diagnostics}.rs`, the wp15a, wp15b and s1c tests; cli `variants.rs`, `rough_score.rs`; viz
`app/mcp/commands.rs`, `controller/events/simulation.rs`, `controller/{results_parity_tests,holder_clearance_*}.rs`,
`controller/tests/{mod,workspace,rapid_collision_verdict_g_rapidframe}.rs`, `state/simulation/tests.rs`, the viz p22_0c test.
Docs: `session/CLAUDE.md` (3,987 characters; two sentry names went from its list), `planning/folder_notes/rs_cam_core__session.md`,
`FEATURE_CATALOG.md`.

## Row 45: the holder check reads the frame of the setup

State: done in the S2 tree, HEAD `93ffa3d58` plus row 43. Nothing is committed. No stop rule is hit.

### What is built

- `ProjectSession::holder_check_mesh(index)` (`session/compute/diagnostics.rs:693`) is the one door. It gives the model mesh in
  the frame of the setup through `setup_mesh` and `geom_cache::cached_transform`. There is no second transform.
- `collision_check`, the batch sweep and the GUI `holder_check_target` (`controller/events/simulation.rs:808`) call it.
- The sweep shares one index per mesh `Arc` (`holder_sweep_meshes`, `diagnostics.rs:954`). Two frames of one model get two indices.
- The stamp has `mesh` (the raw mesh, `Weak`) and `frame` (`TransformKey`: face, rotation, the stock values that the
  transform reads). They replace the part `model` of the table in section 2. `stock_box` stays: other checks read it.

### The four inputs are in one frame

| Input | Place |
|---|---|
| path | `session/compute/generation.rs:129`: the op gets the mesh from `cached_transform` and emits in that frame |
| mesh | `diagnostics.rs:693`, then `session/heights.rs:602-608`: the same `cached_transform` |
| obstacles | `compute/obstacle.rs:89` (each value is in the setup frame) and `:480` (the resolver); door `diagnostics.rs:767` |
| stock box | `session/shoe.rs:277` gives `heights_stock_bbox`, the box that generation uses (`generation.rs:147`) |

### Counts

Asymmetric solid (slab, tower, foot), stock 60 x 40 x 95 mm. The reference is independent: the test moves the path back to the
model frame and checks it against the raw mesh.

| 30 mm stick-out | Top 0 | Top 90 | Top 180 | Top 270 | Bottom 0 | Left 0 |
|---|---|---|---|---|---|---|
| before (raw mesh) | 855 | 409 | 1189 | 609 | 1184 | 2208 |
| reference | 855 | 761 | 856 | 761 | 866 | 581 |
| core door, sweep, stored record, GUI door | 855 | 761 | 856 | 761 | 866 | 581 |

- Invented strike: Left at 60 mm stick-out has 0 strikes in the reference. The raw mesh gives more than 0. The door gives 0 now.
- Turn from 0 to 180 degrees after a check: the record reads "not checked". The stock box is equal before and after the turn,
  and the test puts the same path back, so only `frame` can see the turn.

### Red first, and injections

Before the repair, 3 of the 4 core tests were red, and the GUI test was red. The fourth core test checks the fixture itself.
Each injected file is restored and equal. After the injections I changed test code only (lint).

| Injection | Red test |
|---|---|
| raw mesh in the core door | `each_setup_gives_the_strikes_of_its_own_frame`, `a_clean_turned_setup_has_no_invented_strike` |
| raw mesh in the GUI door | `the_gui_check_gives_the_core_count_in_each_setup` |
| index shared by model id | `each_setup_gives_the_strikes_of_its_own_frame`, at the sweep |
| no frame in the stamp | `a_turned_setup_reads_as_not_checked` |

### G-code

21 programs of the final CLI against `g_cp43` and against the S2 programs: the code lines and the comment lines are equal. There
is no new warning line and no lost one. **This gate cannot see the repair**: each of its jobs is Top at 0 degrees, and most
use `cli run`, which runs no holder check. The proof of the repair is the two sentries. I did not run a turned job through the
CLI, and I did not open the 22nd program (`base.nc`, the user's project).

### Tests on the final code

| Run | Result |
|---|---|
| core sentry `g_holderframe` | 4 passed |
| core sentries, 10 targets (with it) | 56 passed, 0 failed |
| core `--lib session diagnostics geom_cache collision` | 308 passed, 0 failed, 1 ignored |
| 18 wide core targets | 75 passed, 0 failed, 6 ignored |
| core source scans, 19 targets | 1 failed: `no_product_file_names_a_test_door` (in `triage.md`) |
| cli, all | 0 failed |
| viz `--lib` | 784 passed, 0 failed, 3 ignored |
| viz integration, 15 targets | 1 failed: `readiness_paints_one_row_per_limit_g_readylimits` (in `triage.md`) |
| viz source scans, 36 targets | 1 failed: `no_surface_matches_a_limit_p29_10` (in `triage.md`) |
| mcp; `check --features web` | 43 passed; rc 0 |
| clippy (workspace, all targets, three features); rustfmt | rc 0; clean |
| `sha256sum -c tree.sha` (row 43) | 10 of 10 OK |

Not run: the core full gate, `heavy-tests`, the other viz integration targets, the GUI itself. No golden and no pin moved.

### Breaks

- `holder_collision_indices` and `collision_check_with_index` are gone. A comment in the test `..._core_g_colfail.rs:181` still
  names the second one as history; I did not edit that file.
- A Project Curve with a surface model is now checked against the surface mesh. Before, it was checked against its own model,
  often with "not applicable". A missing surface model gives `Failed`; generation refuses that case too.
- Test only: `ScriptedLane.collision_motion` is `collision_requests`.

### Search: other places that compare with a raw model mesh (not repaired)

One suspect. I read the code; I ran no test for it.

- `crates/rs_cam_viz/src/controller/events/simulation.rs:415` (used at `:446`): the GUI gives the RAW mesh as `deviation_model`.
  The contract at `rs_cam_core/src/compute/simulate.rs:426` wants the model moved by `-stock_bbox.min`. I found no code that
  moves it before `compute_deviations` (`simulate.rs:3329`). With a stock origin other than zero, the deviation colours are then
  wrong. It also takes the first model with a mesh, not the model of the ops. It compares the simulated stock, not a path.

These places read a raw mesh and handle the frame:

- `rs_cam_cli/src/variants.rs:812`, `session/compute/simulation.rs:690` (no answer on a turned setup)
- `session/reach.rs:152`, `session/multitool.rs:775`, `session/selection_status.rs`, `export/runbook/scene.rs:73`
- `compute/stock_change_apply.rs:187` (maps the mesh with `apply_to_mesh`)
- viz `gpu_upload/overlays.rs:335`, `gpu_upload/drawing.rs:164`, `web/bulk.rs:343`
- `compute/obstacle.rs:473` and `:538`: an obstacle mesh is in the setup frame by definition

### Rulings applied

Open points of section 9: 1 is repaired. 2, 3 and 4 stay as they are by your ruling. The viz tests stay in the module and the
limit stays 50. Point 5 is open.

### Open points

1. The deviation colours (the suspect above).
2. After a turn of the setup, the GUI keeps its old path until the op is generated again. "Re-check" then compares the old path
   with the mesh in the new frame. The session refuses to store that answer, so the header stays correct. The GUI row and the MCP
   reply show the count. I read this in the code and did not test it.
3. When the transform is not in the memo, the GUI door does it on the UI thread. Usually generation has filled the memo. The
   memo holds one frame per model, so a project with many turned setups can miss it.

### Files of row 45

- New: core `tests/the_holder_check_reads_the_setup_frame_g_holderframe.rs`.
- Changed core: `src/session/holder_checks.rs`, `src/session/compute/{diagnostics,tests}.rs`, `src/maps/geom_cache.rs`,
  `src/compute/collision_check.rs` (doc), `tests/common/holder_strike_project.rs`.
- Changed viz: `src/controller/events/simulation.rs`, `src/compute/worker.rs` (doc),
  `src/controller/holder_clearance_{scope_g_holderscope,staleness_g_holderstale}.rs`.
- Docs: this file, `planning/folder_notes/rs_cam_core__session.md`, `FEATURE_CATALOG.md`. `session/CLAUDE.md` is at its limit, so
  the new sentry name is in the folder note only.

## Lead check, 2026-12-28

- Full check: clippy 0, fmt 0, demo job 0, 22 gate programs byte-identical, 133 named core tests, viz 1793 passed (3 known reds),
  cli 130, mcp 43. Only known reds. `p22a` is red with another message than in `triage.md`; no motion changes here, so an
  earlier row moved it (note in `plan_2026-12-26.md`).
- The release app, with no simulation: one part with a pocket that is not in the centre, 13 mm stick-out. Holder contacts at
  Top 0: 408, Top 180: 405, Bottom 0 (part upside down): 408. The header names them. After a turn of the setup and a new
  generation the header has no holder line, only `export.not_simulated`.
- The simulation gave 147 contacts in all three positions, also before the repair.
