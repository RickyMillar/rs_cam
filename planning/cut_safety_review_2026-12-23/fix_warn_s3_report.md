# Report: warnings stage S3, the header names the warnings of the simulation triage (rows 6d and 6a-3)

2026-12-29. Base `ec2867fa7`. This text replaces my stop report. The lead answered its two decisions with yes (end of `brief_warn_s3.md`).
Evidence folder: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/w3/` (`w3/` below).

**Result.** The five warnings reach the G-code header through each export door. No motion line changes on the six jobs.
The first version gave 12 new lines, and 6 were false: each `project.plunge_class_load` line (section 3). The lead asked for the repair (section 9).
With the repair the six jobs get 6 new lines, and each is true at the points that I checked. Sections 1 to 8 describe the state before the repair.

## 1. What is built

- `session/triage_memo.rs`: one memo, one key. `ProjectSession::triage_held(trace, report)` gives the `Arc` that the Warnings tab, the per-op
  diagnostics, `ProjectSession::triage` and the export walk read. The key: the load report, the trace identity, `TriageSessionKey`, the stored
  simulation, the count of holder check stores.
- Decision 2: it reads the stored run only when the given trace is the trace of that run. Else it reads empty evidence plus the holder checks.
- Export walk (`Gate::CurrentFindings`): it reads `own_toolpath_findings` of each emitted op with a current simulation. The class table decides
  which finding writes a line. There is no list of ids.
- Ruling 3: `N rapid move(s) go through stock, K by the holder`, only for K above 0. K counts moves, not contacts (`rapid_holder_contacts`).
- Decision 1: `StoredSimulation` holds the run and its rough coverage readings in one value. The adopt reads them after the store and after the
  modulation. No checkpoint stays (the strong count is equal before and after). A refused adopt changes nothing.
  The readings clear only with the run, so there is no second clear site.
- `triage_builds` counts in the build doors, not in the memo. My first version counted in the memo, and injection 3 could not turn it red.

I did not make the triage cheaper. 82 ms has no single clear part: `diagnostics_with_evidence` 10 ms, `MeasurabilityReport` 10 ms (built two times).

## 2. Differences from the design

- The design gives 540 to 750 ms for one edit. I measure 108 ms at the base on an idle machine. The design numbers had a machine load of 13 to 16.
- The GUI passes no trace when its view is not current. Then its header says "not simulated" and has no triage line.
- MCP `get_diagnostics` builds its own triage from the diagnostics that it already holds (`controller/events/compute.rs`, not changed in this
  respect). It reads the same coverage slot. It does not read the memo.
- **Correction of my stop report, section 4.** The holder findings that the GUI keeps with no simulation come from `verdict_findings`, not from
  the triage. With no trace the triage is empty.

## 3. The six jobs: each new line, and if it is true

Base: `cut/55/N4/`. New: `w3/S3/`, same job files, cells and switches. `cmp` of all lines that are not comments: equal for the 6 programs and the
6 per-tool programs.

| Job | New line | True? |
|---|---|---|
| `rest`, `front` | `Tool project.link_cuts_stock Back bulk rough 18 mm` | yes |
| `riv2_geo`, `riv8_geo`, `riv2_cp` | `Part project.rough_leaves_islands` (the 3D Rough) | yes |
| `shelf` | `Part project.rough_leaves_islands adaptive3d1` | yes |
| `riv2_geo`, `riv8_geo`, `riv2_cp` | `Tool project.plunge_class_load Face 5` | **no** |
| `riv2_geo`, `riv8_geo`, `riv2_cp` | `Tool project.plunge_class_load` (the 3D Rough) | **no** |

- **Link** (`w3/link.py`, a sweep of the `rest` G-code at 0.05 mm). Move 31339 at Z 8.25 meets 0.75 mm2 of wood that stands up to 7.5 mm over it.
  The pass step is 4.125 mm. The triage says 6.85 mm. It is one sliver on one move. I did not sweep `front`: its message has the same move and numbers.
- **Islands** (`w3/isl.py`, a sweep at 0.1 mm against the mesh and the reachable floor). I checked 3 or 4 named points for each job. At least one
  free island per job stands over the 1.00 mm limit:
  3.7 mm (`riv2_geo`), 1.9 mm (`riv8_geo`), 1.3 mm (`riv2_cp`), 17.5 mm (`shelf`). The `riv2_cp` islands are one cell wide and near the limit.
  My script has no mesh outside the model, so 5 points near the model edge (3 of `riv2_cp`, 2 of `riv8_geo`) give no usable number. I did not check each island of the lists.
- **Plunge class** (`w3/truth.py`). The text says "154 of 154 vertical-dominant moves exceed 500 mm/min, peaking at 500 mm/min (1.0x)".
  The highest Z rate of a plunge-class move in the three programs is 500.0 mm/min, and the plunge rate is 500. No move is over it.
  Cause, from the code: the reading compares `ratio > 1.0` with no tolerance (`machine/kinematic_utilization.rs`, `sim_triage.rs::plunge_class_finding`),
  and since rows 25 to 59 the moves run at exactly the plunge rate. So a rounding error of the ratio is enough. I did not print the ratio itself.
  The base has the same false finding in its triage: the base CLI logs hold the same text. This stage puts it in the program.

## 4. Injections

Copies outside the repository; `cmp` clean after each restore (`w3/inj.log`). Without an injection: 6 passed.

| Injection | Result |
|---|---|
| 1. no read in `CurrentFindings` | red: 3 tests, the five lines are missing |
| 2. no freshness test | red: `an_op_that_is_not_fresh_has_no_old_finding` |
| 3. the walk builds its own triage | red: `one_state_builds_the_triage_one_time` |
| 4. `rest_slower_than_fresh` as a Part warning | red: `an_info_finding_of_the_triage_writes_no_line` |

I made no injection for the ruling 3 case or for the viz door test.

## 5. Time of one edit, rivmap100 (0.77 M samples, release-fast, 3 runs of each side, interleaved, median of 9 in each run)

| Edit | Base ms | After ms |
|---|---|---|
| rename (keeps the run) | 108.1, 106.9, 112.0 | 103.9, 106.3, 104.5 |
| feed edit (drops the run) | 20.9, 21.3, 22.1 | 21.8, 20.5, 22.7 |

The edit does not cost more. The differences are inside the spread of the runs.

## 6. Tests

| Run | Result |
|---|---|
| core `--lib` | `FAILED. 3109 passed; 8 failed; 15 ignored`: the 7 known names and the clock test `the_envelope_meets_its_time_budget` (known, `fix_55_report.md`) |
| 42 core test files | 39 green, 3 red. Two are known: `p22_0c::a_shank_wider_than_the_cutter_meets_standing_wood`, `k6::a_ramp_that_rubs_..` (1342 to 2100). The third, `folder_maps_name_real_files_f140`, needed the file map line; green now, `ok. 4 passed` |
| new sentry, final tree | `ok. 6 passed; 0 failed` |
| viz `--lib`, final tree | `ok. 795 passed; 0 failed; 4 ignored` (it holds `g_frametime`, `g_rapidframe`, `g_roughcov`) |
| 14 named viz test files | all `0 failed` |
| cli, mcp | all `0 failed` |
| clippy core (three features), viz, cli, mcp, all targets, `-D warnings` | rc 0 |
| `rustfmt --check`, 36 Rust files | clean |

Core `--lib` and 39 of the 42 core files ran before the last format pass on 4 files and the doc edits. I did not run the known reds with my change off;
I compared the names, and for k6 and p22_0c the numbers, with the earlier reports.
**Not run:** the core files that are not in my list, each `heavy-tests` or `research` binary (clippy compiled them), the other viz test files, `perf_golden_sim_metrics`.

## 7. Moved tests

- `state/simulation/tests.rs`: the build counts read `session.triage_builds()`; `evidence_movement_invalidates_the_cached_triage` is now
  `.._cached_findings`, because the view holds no triage. The thin wood test (row 34) expects the same `Arc` after a view change: the triage reads the session.
- `g_roughcov` (viz): the assert on the view memo went with the memo. Before I deleted it, a temporary test compared the slot with it after an adopt and after a rename: equal.
- 8 core test files and 4 viz files give the new field `coverage_checkpoints: Vec::new()`. No golden file changed.

New viz tests: `the_session_keeps_the_readings_and_no_checkpoint`, `the_gui_door_and_the_cli_door_write_one_island_line` (also: one build for one
edit), `a_view_that_did_not_adopt_the_run_reads_no_finding_of_it`. Decision 2, case 1 is `no_simulation_with_a_holder_hit` in the core sentry.

## 8. Breaks

- `ProjectEvidence::rough_coverage` is gone. `AdoptSimulationArgs` has the new field `coverage_checkpoints`.
- `ProjectSession::triage()` returns `Arc<SimulationTriage>`. `rough_coverage_for_run` is `pub(crate)`.
- Viz: `RoughCoverageMemo`, `RoughCoverageRunKey` and `rough_coverage_of_results` are gone.
- The text of the rapid row has the holder part when K is above 0. A program can have more warning lines.

## 9. The repair of the false plunge line

**The cause, measured** (a temporary print, restored; `w3/M/`). Each false case reads 500.00000000000006 mm/min against 500.0: ratio
`1.0000000000000002`, one floating point step over 1. For Face 5 that is 154 of 154 plunges, for the 3D Rough 24 of 44, 197 of 267 and 306 of 363.

**The rule.** `is_over_plunge_rate(ratio, plunge_rate)` in `machine/kinematic_utilization.rs`: `(ratio - 1) * plunge_rate > PLUNGE_RATE_MARGIN_MM_MIN`.
The count `over_1x` and `PlungeClassObservation::is_over_plunge_rate()` read it with the same ratio. `plunge_class_finding` reads the method and has no
compare against 1.0. `peak_ratio` and `over_2x` do not change.

**The margin** is 0.5 mm/min: half of the last digit of the coarsest F word. Feed decimals of the posts: grbl 0, grblhal 0, linuxcnc 1, mach3 1.
A post cannot have fewer than 0. The test `the_plunge_margin_is_half_of_the_coarsest_f_digit` holds this against the four posts.

**One difference from the message.** The finding does not read `over_1x > 0`. The hand-built reading in `kinematic_surfacing_p4.rs` has `over_1x: 14`
for each ratio, 0.9 included, so that form fires there. The method gives the same answer on each measured reading, and no old test changes.

**Tests** (`tests/kinematic_utilization_p2.rs`): `a_descent_at_the_plunge_rate_is_not_over_it_g_triageheader`. At 500, one step over 500, and
500 * (1 + 1e-12): `over_1x` is 0 and there is no finding. At 501: Caution. At 1001: Critical. `Critical` starts above 2x, as before, so exactly 2x stays Caution.
Injection (margin replaced by 0): red, `feed 500.0, ratio 1.0000000000000002`, left 1, right 0. Restored, `cmp` clean.

**The six jobs** (`w3/S3b/` against `cut/55/N4/`): the 6 false lines are gone, the 6 true lines stay, no other comment line differs from the first
version, and the motion lines of the 6 programs and the 6 per-tool programs are equal.

| Run, final tree | Result |
|---|---|
| core `--lib` | `FAILED. 3109 passed; 8 failed; 15 ignored`: the same 8 names as in section 6 |
| 22 core test files that name the plunge class or the utilisation | 21 green; 1 red, `k6::a_ramp_that_rubs_..`, known. `plunge_guard_ab_p3` has one test and it is ignored, so it proves nothing here |
| `g_triageheader` sentry | `ok. 6 passed; 0 failed`: a real overspeed still writes the line |
| viz `--lib` | `ok. 795 passed; 0 failed; 4 ignored` |
| clippy core, all targets, three features | rc 0 |
| `rustfmt --check` of the 3 files | clean |

Not run again after the repair: the 14 viz test files, cli, mcp, the other core files of section 6, the clippy of viz, cli and mcp.

Files added by the repair: `crates/rs_cam_core/src/machine/kinematic_utilization.rs`, `crates/rs_cam_core/src/stock/sim_triage.rs`,
`crates/rs_cam_core/tests/kinematic_utilization_p2.rs`. No decision is open.
