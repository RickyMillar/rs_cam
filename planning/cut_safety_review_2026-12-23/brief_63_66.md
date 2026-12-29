# Brief: rows 63 and 66, two small repairs with no effect on G-code

Base: the commit of row 42 (`git log -1` when you start; `crates/` must be clean). One agent, two small parts.
Read first: root `CLAUDE.md`, the `CLAUDE.md` of `crates/rs_cam_core/src/feeds/` and of `crates/rs_cam_viz/src/app/`, rows 63 and 66 of `QUEUE.md`,
section 12 of `fix_44_report.md`.

## Row 66: a measured point reads the edge, not the pick depth

`SafeEnvelope::judged_ceiling` (`feeds/envelope.rs`) takes the lower of the drawn value and the `ExactRole::Pick` depth where the width of the
point is equal to the stated or the proposal width (`< 1e-12`). The pick depth is solved at another chip. It is right for the DECLARED points
(the stated cut, the proposal, a plot click). A MEASURED sample of the simulation (`placement_of_measured`, `judged_value`) that has this exact width
gets the pick depth too: 2.384 mm at 6.000 mm, but 5.89 mm at 5.999 and 6.001 mm (`shelf`: the warning says 634 %).

Design: the read states which point it judges (a small enum, no bool). A measured point uses the drawn edge or the `CurveChip` value, never `Pick`.
A declared point does not change. `each_placing_margin` and `axis_reading` both get the answer from the one function, so placement and text agree.
Look for the same fault at `VendorDepthTable` and in `trace/` and `limits/`.

Sentry: one test. The ceiling of a measured point is continuous over the stated width and over the proposal width (at the width, and 0.001 mm on
each side), and the declared point still reads the pick depth. Red on the base.

## Row 63: MCP simulation calls run on a window that does not paint

`mcp_run_simulation` (`rs_cam_viz/src/app/mcp/simulation.rs`) puts `AppEvent::RunSimulation` in the event queue. Only `handle_events` in a painted
frame reads the queue. On a locked screen the call waits without end. `off_frame_pump` runs `pump_dispatch` with no frame.

Design: store the response sender first, then give the event to the controller at once (`handle_internal_event`), as the dispatch of
`generate_all` starts its work with no frame. The refusal of a job with no toolpath must still answer the call. Do the same for each other
`events_mut().push` in that file if its event needs no `egui::Context` and no frame; name each one that you leave and why. Do not move `handle_events`.

Sentry: one viz test that calls the MCP door and only `off_frame_pump` (or the door that a test can reach), and gets the reply. Red on the base.

## Proof and rules

- The 22 gate programs are byte-identical to the base (`cut/42/gate.sh` shows how; base programs `cut/speed/g_r42`).
- The six jobs of `cut/59/jobs/`: byte-identical programs except warning lines. List each warning text that changes, old and new.
- Gates: core `--lib`; the core test files whose name holds `envelope`, `limit`, `p13c`, `p19`, `p20`, `p29`, `k2b`, `k7`, `s3depth`; viz `--lib`
  and the viz MCP tests; cli; mcp; clippy of core and viz with the three core features; `rustfmt --check` of your files.
- Compare the reds with `lead/chk_r42.log`. An expected value of a test must move: do not change it, send me the value and the cause.
- One cargo job at a time through `scripts/cargo_lane.sh` with `timeout`. No commit. Only YOU write in `crates/` until your last message; after it no
  job of yours runs. Final copies in `cut/63/final/`. Large files go to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/63/`, not to `/tmp`.
  Stop under 20 GB of free disk. Do not remove files that you did not make. Do not touch `~/.config/rs_cam`: an app run gets a private
  `XDG_CONFIG_HOME`. Give each `rg` a path. Split slow jobs, start long jobs in the background with a log.

Report: `fix_63_66_report.md` in this folder, at most 100 lines. One message at the end or at a stop.
