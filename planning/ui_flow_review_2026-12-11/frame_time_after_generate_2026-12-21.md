# G-FRAMETIME: the idle frame cost after Generate All (2026-12-21 report, fixed 2026-12-23)

Implementer report. The lead decides and commits. Nothing is committed.

## The defect

After Generate All on `planning/rivmap_block_job/nz_wanaka_wide_r2_r1_c025.toml`,
the idle GUI drew about 0.1 frames per second. Each frame of the toolpaths
workspace calls `state::freshness::verdict_report` three times (the status
bar `toolpath_label`, and `workspace_bar::tab_dot` for Toolpaths and for
Readiness). Each call ran `io::export::preflight_warnings`, which:

1. built the emitted toolpaths with `toolpath_in_export_datum` (a copy of
   the moves of each shifted toolpath), only to read their indices;
2. called `ProjectSession::export_warnings` with no memo: the walk of every
   gate of every emitted toolpath (the load verdict copy in
   `export_load_findings`, the stated-cut checks, the envelope placement,
   the freshness hash, the emitted feeds, the holder checks).

The findings half (`cached_verdict_findings`) had a cache already.

## The proof (Task 1)

The instrument is the ignored lib test
`crates/rs_cam_viz/src/controller/tests/frame_time_after_generate_g_frametime.rs`
(`#[ignore = "evidence: .."]`). It opens the project, runs
`handle_generate_all` through the real threaded backend, accepts the plan
resolution, and pumps the controller until it settles. Then it times one
cold call and the median of 5 warm calls of each per-frame reader. Run:

`cargo test -p rs_cam_viz --profile release-fast --lib frame_time_after_generate -- --ignored --nocapture`

The build profile is `release-fast` (the existing directory
`target/release-fast`; no new profile directory).

Project after Generate All: 1 342 633 moves, 5 141 488 trace samples,
generate 264.8 s (before) and 263.6 s (after).

| Reader | Before cold ms | Before warm ms | After cold ms | After warm ms |
|---|---:|---:|---:|---:|
| `SimulationState::current_load_report` | 9061.406 | 0.031 | 8784.166 | 0.011 |
| `SimulationState::cached_verdict_findings` | 3250.016 | 0.063 | 3193.990 | 0.059 |
| `SimulationState::cached_simulation_triage` | 0.059 | 0.059 | 0.058 | 0.058 |
| `io::export::preflight_warnings` | 600.118 | 256.806 | 592.929 | 0.072 |
| `state::freshness::verdict_report` | 261.288 | 262.424 | 0.426 | 0.281 |
| `ui::status_bar::toolpath_label` | 264.380 | 257.452 | 0.282 | 0.267 |
| `ui::workspace_bar::tab_dot` (Toolpaths) | 255.513 | 255.298 | 0.263 | 0.262 |
| `ui::workspace_bar::tab_dot` (Readiness) | 255.449 | 256.952 | 0.263 | 0.259 |
| `ui::workspace_bar::tab_dot` (Simulation) | 0.001 | 0.000 | 0.001 | 0.000 |
| `ui::readiness::rows` | 253.128 | 253.796 | 0.295 | 0.294 |
| **Idle frame readers (warm sum)** | | **769.702** | | **0.789** |

The "before" build is HEAD 0becf639c with the other session's dirty core
files, and it already holds `PlacementMemo` (commit 25f6fc8f0). The lead's
profile (about 10 s per frame) came from an older GUI build without that
memo. At HEAD the cost was 257 ms per export walk, three walks per frame.

Task 4: the idle frame readers take 0.789 ms in total after the fix
(limit: 5 ms).

## The fix (Task 2)

1. **Core, one memo at the owner.** New file
   `crates/rs_cam_core/src/session/export_memo.rs`:
   `ProjectSession::export_warnings` is now the memoised door, and the
   walk is `export_warnings_walk` (`pub(in crate::session)`, in
   `session/compute/export.rs`). The memo keeps the last rows and the key
   they answer. The key holds each input by value or by `Weak` identity:
   - `emitted` and `left_out` of the caller, by value;
   - the load report, by `LoadReportStamp` (its key holds the rows, the
     results, the tools, the material, the post, the machine, the trace);
   - the caller's trace and the stored trace, by `Weak` identity;
   - `TriageSessionKey` (the names, the stock sources, the rest-against-
     fresh comparisons, the stock, the setup faces, and the `Debug` text of
     each toolpath config, each setup, the post and the machine);
   - each stored result: the `Weak` identity of its moves and its drill
     op, its `ResultProvenance` by value (the modulation pass writes the
     tag in place, `compute/simulation.rs:1050`), and `toolpath_revision_at`;
   - the stored simulation: present or not, `simulation_runs` (moved only
     by `store_simulation`) and `simulation_epoch` (moved only by
     `drop_simulation`);
   - `feed_modulation`.
   The key reads no move and no sample. A clone of the session starts
   with an empty memo. `export_warnings_builds()` counts the walks.
2. **Core, the export door walks once.** `export_program` calls
   `export_warnings_walk` directly: one program, one walk. It keeps its
   plain references (`ExportRequest` does not change).
3. **Viz, the scope reads no move.** `io/export.rs` gets
   `export_scope_of` (the `session.export_scope` call with the GUI
   freshness rule). `emitted_toolpaths` and `preflight_warnings` both call
   it; `preflight_warnings` no longer builds the shifted toolpath copies.

## Where the code differs from the brief

- The brief asked to key on an epoch or a generation counter where one
  exists. The key reuses `simulation_runs`, `simulation_epoch` and
  `toolpath_revision`, and holds every other input by value or identity,
  in the style of `load_report.rs`. No new counter.
- `sim_trace_is_fresh_for` already reads the hash once per result through
  `PlacementMemo::hash_of` at HEAD. No change there.
- The models are not in the key. A model edit drops the result of each
  dependent toolpath (the dependency edges), and the result identity is in
  the key. An emitted toolpath always has a result.

## Sentries (Task 3) and injections

New lib tests in the inline `mod tests` of
`crates/rs_cam_core/src/session/export_memo.rs` (inline, so the
`effects_are_stamped_wp19` resolver does not count one more test file):

- `an_unchanged_call_walks_once_and_a_rename_walks_again_g_frametime`:
  the fixture op cuts at twice its stated feed, so a row
  (`export.feed_above_stated`) names it. A second call does not walk. A
  rename through `Command::ReplaceToolpathConfig` keeps the result; the
  rows and the batch verdict (`batch_verdict_report`) then name the new
  name, and the rows equal the walk.
- `a_new_result_and_a_new_trace_walk_again_g_frametime`: a new result at
  the stated feed removes the row; a new trace, and then a trace in a new
  allocation, with the same report, walk again.
- `a_clone_starts_with_an_empty_memo_g_frametime`.

Injections (each restored with `command cp -f` from a copy outside the
repository; `cmp` confirmed each restore):

| Injection | Result |
|---|---|
| 1. Remove `key_session.matches(session)` | RED: `the rename was missed` (left 1, right 2) |
| 2. Compare the trace presence only, not its identity | RED: `a trace in a new allocation was missed` |
| 3. Remove the report stamp and the result compares | RED: `the new result was missed` |
| None (green) | `test result: ok. 3 passed; 0 failed` |

## Gates

| Gate | Result |
|---|---|
| core `--lib export_memo` | `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 3055 filtered out` |
| core `--lib session` | `test result: ok. 224 passed; 0 failed; 1 ignored; 0 measured; 2833 filtered out` |
| viz `--lib` (`-j 2`, `--test-threads 2`) | `test result: ok. 778 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out` |
| evidence (release-fast, `--ignored`) | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 780 filtered out` |
| session folder sentries (12 core `--test`) | 12 binaries, 68 passed, 0 failed |
| controller folder sentries (7 viz `--test`) + `a_collision_is_the_same_warning_on_every_surface_q6` | 8 binaries, all `ok` (after the pin move below) |
| mcp | 2 binaries, 43 passed, 0 failed |
| cli | 23 binaries, 130 passed, 0 failed |
| workspace clippy (root "Full lint") | clean |
| rustfmt `--check` on each changed file | clean |

The viz `--lib` gate ran before the pin move and before the
`indexing_slicing` expectation; neither change touches the viz lib code.

## Moved pin

`crates/rs_cam_viz/tests/effects_are_stamped_wp19.rs`
`MAX_EXCLUDED_FILES`: old 49, new 50. Why: the new controller test child
`frame_time_after_generate_g_frametime.rs` is one more excluded test file;
the doc comment of the constant names it. The pin moved for each earlier
test child in the same way.

## Breaks

- `ProjectSession::export_warnings` takes `report: &Arc<ToolLoadReport>`
  and `sim_trace: Option<&Arc<SimulationCutTrace>>` (was `&ToolLoadReport`
  and `Option<&SimulationCutTrace>`). The callers in the workspace
  (`verdict.rs` `batch_verdict_report`, viz `preflight_warnings`) pass the
  `Arc` of `tool_load_report_for` and the trace `Arc`.
- The unmemoised walk is `export_warnings_walk`, visible only inside
  `crate::session`.
- `load_report::same_allocation` is `pub(super)` (was private).
- `session/CLAUDE.md`: the file map names `export_memo.rs`. To keep the
  file at 4 000 characters, two lines are shorter: "The one door ... is"
  became "The one door ...:", and the heights line "warns, never refuses"
  became "warns".

## Open points

1. **The first frame after a simulation still stalls about 12 s.**
   `current_load_report` (cold 8.8 s) and `cached_verdict_findings`
   (cold 3.2 s) build once on the frame after the simulation lands. This
   is a one-time cost, not a per-frame cost, but the GUI freezes for that
   time. Moving these builds to a worker lane is a separate item.
2. The first `preflight_warnings` call after the simulation walks once
   (cold 593 ms).
3. `target/release-fast` (7.7 GB) stays; the brief allows its deletion.
   The lead may want it for the next profile.
