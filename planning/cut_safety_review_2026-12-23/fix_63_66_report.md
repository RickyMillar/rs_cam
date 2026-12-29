# Rows 63 and 66: report of the implementer (2026-12-29)

Base: 4e5caf99e. Not committed. The changes have no effect on G-code.
Data: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/63/` (`base/`, `final/`, `logs/`, `t_r66/`, `p1/`).

## Row 66: a measured sample reads the drawn edge (`feeds/envelope.rs`)

- A new private enum `PointOrigin { Declared, Measured }` states which point a read judges.
  `judged_ceiling`, `judged_margin` and `axis_reading` take it.
- `Measured` reads the drawn edge at every width. `Declared` reads as before.
- `each_placing_margin` (placement) and `judged_value` (text) use the same function, so they agree.
- `VendorDepthTable` passes through the same function. It holds no `Pick` depth, so it had no visible fault.
- `trace/lineage.rs` and `limits/project.rs` hold no copy of the fault.

The brief permits the drawn edge or `CurveChip`. I chose the drawn edge: one value has no step at any width.
I measured the difference between the two on the envelope fixtures:

| Limit | Drawn edge against `CurveChip` | Rows |
|---|---|---|
| `Rigidity` | -0.034 % to +0.208 % | 144 |
| `VendorDepthTable` | 0 to +0.077 % | 96 |

The drawn `Rigidity` edge stands up to 161.7 % above the `Pick` depth. That was the size of the fault.

## Row 63: the simulation calls need no painted frame (`app/mcp/simulation.rs`)

- `mcp_run_simulation` stores the response sender, then calls `handle_internal_event(RunSimulation)`.
  The refusal of a job with no toolpath answers the call.
- The four jump pushes go through a new function, `mcp_move_playhead`. It moves the playhead in the call.
- No `events_mut().push` remains in this file. `handle_events` did not move.
- After a move back, `mcp_move_playhead` sets `pending_checkpoint_load`. The panel arm in `app/input.rs` also
  clears this flag on a forward jump; the MCP function never clears it. Only the next painted picture reads it.
- Order: on the base, the automatic regeneration could run between the call and the queued run. Now the run
  starts in the call, as `generate_all` does.

Events that stay in the queue. All are in `app/mcp.rs`, which the brief does not give me:

| Place | Event | Why it can stay |
|---|---|---|
| lines 460, 495 | `SwitchWorkspace(Toolpaths)` | it changes only the view; no reply waits for it |
| lines 519, 700 | `SwitchWorkspace(Simulation)` | the same; its handler is an app arm (`app/input.rs:344`) |

## Sentries and injections

| Test | Injection | Result |
|---|---|---|
| `a_measured_point_reads_the_edge_and_a_declared_point_the_pick_depth` | base code | red: 4.985 mm at 1.2 mm; 11.0679 and 11.0677 mm beside it |
| the same | none | green: 11.0677 mm at 1.2 mm; 11.0387 mm at the proposal width 2.710 mm |
| `the_simulation_calls_answer_with_no_painted_frame` | base code | red after 60 s: no answer |
| the same | jumps through the queue | red: playhead 208, expected 1 |
| the same | sender stored after the start | red: no answer on the empty job |
| the same | none | green |

After these runs I changed one assertion in each test for clippy (`panic!`, indexing). The checks are the same.
Both tests are green after the change. I did not repeat the injections.

## Programs

- 22 gate programs against `cut/speed/g_r42`: 22 programs, 0 differ.
- Six jobs against `cut/42/p2` and against a new run of `cli_r42`: all six `.nc` files are byte-identical.
- The logs in `cut/42/p2` are older than `cli_r42`: they lack the row 42 text "a cut starts above its planned
  start". So I ran `cli_r42` again (`cut/63/base/`) and compared the texts with that run.

Two warning texts change, both `project.sim_outside_envelope`:

- `front`, "Front bulk rough 18 mm"
  - old: 13803 of 122458 samples; rigidity by 53 % (move 8022: depth 3.75 mm, width 3.60 mm, limit 2.46 mm)
  - new: 13797 of 122458 samples; rigidity by 25 % (move 16708: depth 4.00 mm, width 17.80 mm, limit 3.19 mm)
- `shelf`, "adaptive3d1"
  - old: 4616 of 6252 samples; rigidity by 634 % (move 371: depth 17.50 mm, width 6.00 mm, limit 2.38 mm)
  - new: 4616 of 6252 samples; rigidity by 206 % (move 368: depth 17.50 mm, width 12.91 mm, limit 5.72 mm)

## Gates

| Gate | `test result:` | Reds |
|---|---|---|
| core `--lib`, three features | 3159 passed; 2 failed; 16 ignored | base reds: `a_fresh_level_cuts_the_band_of_a_sweep_region_p43`, `column_deviations_pointwise_against_flat_model` |
| core, 45 listed files | 43 files ok, 2 files red | base reds: `a_sample_states_its_cut_kind_p29_3` (4 passed; 2 failed), `a_rough_plans_its_cut_.._k5_centrecut` (7 passed; 1 failed) |
| viz `--lib` | 798 passed; 0 failed; 4 ignored | none |
| viz `--lib`, feature `web` | 810 passed; 0 failed; 4 ignored | none |
| viz, 30 listed files | 28 files ok, 2 files red | base reds: `no_surface_matches_a_limit_p29_10` (4 passed; 1 failed), `readiness_shows_the_limits_g_readylimits` (4 passed; 1 failed) |
| cli | 130 passed; 0 failed | none |
| mcp | 43 passed; 0 failed | none |
| clippy, core and viz, three features | rc 0 | none |
| `rustfmt --check`, three files | rc 0 | none |

- There is no new red. `the_envelope_meets_its_time_budget` was red in `chk_r42.log` and is green here.
- The core `--lib` run and the viz `web` run were before the clippy changes in the two tests. After those
  changes I ran the `feeds::envelope` tests (6 passed; 0 failed), viz `--lib` (the result above) and clippy.
- I did not run the other viz test files, nor the core files outside the name filter.

## Breaks, moved pins, open points

- No break. No expected value of an existing test moved. No golden file changed.
- No advisor tool exists in this session, so I did not call the advisor.
- I tested row 63 with `off_frame_pump` in a unit test, not with a real app on a locked screen.
