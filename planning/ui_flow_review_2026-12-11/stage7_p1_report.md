# Stage 7 P1 (F03) report: the playhead after a run

Implementer report, 2026-12-17. No commit. No GUI launch, no capture.

## What I built

- `SimulationState::toggle_playback(&mut self)` in
  `crates/rs_cam_viz/src/state/simulation/playback_state.rs`. It is the one
  owner of Play and Pause. Pause sets `playing = false` and keeps the
  playhead. Play sets `current_move = 0` first when
  `current_move >= total_moves()`, then sets `playing = true`.
- `crates/rs_cam_viz/src/controller/events/mod.rs`: the
  `UiCommand::ToggleSimPlayback` arm calls `self.state.simulation.toggle_playback()`
  and nothing else.
- `crates/rs_cam_viz/src/controller/events/compute.rs`,
  `adopt_simulation_result`: the `else` branch sets
  `current_move = total_moves()` and `playing = false`. The
  `pending_inspect_toolpath` branch stays first and unchanged. `results` is
  set at :937, above this block, so `total_moves()` reads the new run.
- New test `a_run_ends_at_the_last_move_s7` in
  `crates/rs_cam_viz/src/controller/tests/simulation_state.rs` (the file
  that exists; a new file needs a `mod` line in `tests/mod.rs`, which the
  brief does not give). It adopts through `inject_sim_results` (the drain
  path), then toggles through `handle_internal_event(UiCommand::ToggleSimPlayback)`
  so the arm is inside the proof. Cases: adopt gives playhead `total` (10),
  not playing; toggle gives move 0, playing; toggle again pauses; at move 5
  a toggle keeps move 5 and plays (this stops a "toggle always rewinds" bug).

## Where the code differs from the design

- The design names `SimulationPlayback::toggle_playback`. `total_moves()`
  reads `SimulationState::results`, which `SimulationPlayback` cannot see,
  and the `impl SimulationPlayback` blocks are in `state/simulation.rs`
  (not owned). `playback_state.rs` is an `impl SimulationState` fragment,
  so the method is `SimulationState::toggle_playback`. Same file, same rule.

## Other Play sites (rg `ToggleSimPlayback`, `playing = true`, `!..playing`)

All already go through the one arm; no change:
- keyboard / action `ActionId::PlayPause` (`ui/actions.rs:979`);
- the timeline button (`ui/sim_timeline.rs:296`);
- MCP `toggle_sim_playback` (the `UiCommand` table, `ui_command.rs:520`).
No non-test site sets `playing = true`. Every other site sets
`playing = false` only.

Restart side effects: `handle_sim_jump_to_start`
(`controller/events/simulation.rs:94-100`) sets only `playing = false` and
`current_move = 0`. The restart in `toggle_playback` leaves the same
playhead state. The live stock follows the playhead group in
`app/simulation.rs` as for any backward jump (no new code, per design §3.1).

## Injections

| Injection | Result |
|---|---|
| `current_move = 0` back in adopt | red: `simulation_state.rs:381` `left: 0 right: 10` |
| `toggle_playback` does not reset at the end | red: `simulation_state.rs:388` "Play at the end restarts at move 0" `left: 10 right: 0` |

Each file restored with `command cp -f` from the scratchpad copy; `cmp` clean.

## Moved pins

None. The two E4 pins stay: `controller/events/simulation.rs:985` pins
move 0 after a RELEASE (new run submit), `controller/tests/simulation_state.rs:360`
pins move 0 after a RESET. No test in the viz crate or the MCP crate pinned
move 0 after an adopt (the full viz run is green). `view_simulation.rs:206`
toggles with no results: `0 >= 0` resets to 0 and plays, so it stays green.

## Test results

- `test -p rs_cam_viz -q --lib a_run_ends_at_the_last_move_s7`:
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 771 filtered out`
- `test -p rs_cam_viz -q --lib -- --test-threads 2` (holds the controller
  simulation tests, `events/simulation.rs` tests, `view_simulation`):
  `test result: ok. 770 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 72.66s`
- `test -p rs_cam_mcp -q`: `test result: ok. 43 passed; 0 failed` and
  `test result: ok. 0 passed; 0 failed` (doc tests).
- Whole viz crate, `test -p rs_cam_viz -q --no-fail-fast -j 4 -- --test-threads 2`:
  rc 0, 219 `test result:` lines, all `ok`; sum 1780 passed, 0 failed.
- `clippy -p rs_cam_viz --all-targets -- -D warnings`: rc 0 (only the
  known future-incompat notes for `nom` and `quick-xml`).
- `rustfmt --edition 2024 --check`: clean on the four files.
  `git status --short crates` shows only the four files (no cascade).

## Breaks

- Behaviour: after a run the playhead is at `total_moves()`, not 0. MCP
  `mcp_sim_playback_state` reads `total` after a run; the reply shape does
  not change.
- No API removed. The inline toggle in the arm is gone.

## Open points

- Capture for the lead: `load_project`, `generate_all`, `run_simulation`,
  `set_ui_view workspace=simulation`; the stock shows the result.

## Lead closure (2026-12-17)

- Reviewed by path: the adopt branch (`playing = false` kept; the inspect
  branch first), the one-line `ToggleSimPlayback` arm,
  `SimulationState::toggle_playback`, the test. The method sits on
  `SimulationState` (it needs `total_moves()`): accepted.
- Captures (release build from this tree, dome_job_obstacle, generate_all
  then run_simulation, Simulation workspace, Navigate tab):
  `s7_p1_after_run_at_end.png`: the timeline reads 5:47 / 5:47, "Move
  985 / 985" on Scallop Finish 2, the final stock. `s7_p1_play_at_end_restarts.png`:
  Play, 30 frames, Pause: the playhead reads 4:44 / 5:47 (paused, two
  reads equal). Playback only advances, so the restart at move 0 happened.
- The old capture `s7_p1_before_playhead_at_start.png` is the before.
