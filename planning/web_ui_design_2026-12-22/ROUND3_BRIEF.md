# Round three brief

## Operator rulings, 2026-12-22 (verbatim)

- "I like the hover over on A but the overall feel of B. lets run with that."
- "Lets make sure we retain all the visuals like the heights tabs and dont loose stuff like that."
- "Also the feeds and speeds charts and the chards from simulation. Those are important that we retain the info in them."
- "I also think that thumbnail area would be a great way to show progress and only show the full sim when done"
- "Also, think about the dependency lines we have at the moment in the UI. I hope thats factored in too"

Earlier rulings that still hold: no chat box, only small AI change marks with Undo and Keep; no side-by-side
comparison as the base of the app; calm, no text clutter.

## Goal

One page, `r3.html`: the look of `r2b` (floating panels) with the hover card of `r2a` (large picture; the main 3D view
does not change on hover). Keep `r2a`, `r2b` and round one as they are.

## 1. Keep list

Each item keeps its INFORMATION. The form can improve. Read the source for the full content and the hover text; do not
work from the picture alone. Pictures of the present app are in `reference/`. Sources are under `crates/rs_cam_viz/src/`.

| Item | Source | Picture |
|---|---|---|
| Heights diagram: 5 levels, stock and model boxes; each height has a value and an Auto or reference choice | `ui/properties/operations/height_diagram.rs:428` | `tp_heights.png` |
| Per-operation shape diagram | `ui/properties/operations/registry.rs:108` | none |
| Entry, lead-in and dogbone diagrams | `ui/properties/linking_dressup.rs:965` | `tp_linking.png` |
| Safe cut chart: depth x width, each named limit line, planned and suggested marks, `Use suggested`; the bar form for one axis | `ui/feeds/envelope.rs:944` | `tp_passes.png` |
| Feed x RPM chart: max feed, min and max RPM, rubbing line, before derate, now, recommended | `ui/feeds/explore.rs:276` | `tp_passes.png` |
| Speed rows: feed, plunge, spindle, ramp feed, chipload, the locks, spindle policy, recommended values, limits list, vendor data | `ui/properties/feeds_speeds.rs` | `tp_passes.png` |
| Entry preview | `ui/properties/feeds_speeds.rs:1354` | none |
| Simulation: width x depth heat map with over-budget dots | `ui/sim_diagnostics.rs:1615` | `sim_current_*.png` |
| Simulation: FOUR metric cards for the operation at the playhead: chipload, spindle power, tool deflection, cut force. Each has a time-weighted histogram, the limit zone, the peak as a percent of the limit, a verdict, an (i) guide, a flip to the same metric over time, and a button that opens the trace large. A click on a bin moves the playhead | `ui/sim_diagnostics.rs:1212-1760`, `ui/sim_trace_modal.rs` | `sim_current_3d_rough.png`, `sim_current_scallop.png`, `sim_current_project_curve.png` |
| Simulation: feed range line, depth and width ranges, values that the cell size degrades | same | same |
| Simulation: limit rows with percent and verdict, and the cut groups by body, entry, cleanup, link, drill | `ui/sim_diagnostics.rs` | `sim_metrics_groups.png` |
| Simulation: warnings, wasted-time places, findings, hotspots | same | `sim_warnings.png` |
| Simulation: now playing, span, generator item, generation trace | same | `sim_navigate.png` |
| Simulation: cycle time, moves, cut and rapid distance | same | `sim_project.png` |
| Timeline: transport, speed, operation band, sub-bands, markers | `ui/sim_timeline.rs:265,402` | `sim_metrics.png` |
| Stock colour: solid, deviation, by height, with the legend | dock, simulation | `sim_deviation.png` |
| Project feed x RPM scatter | `ui/readiness_panel.rs:519` | `readiness_current.png` |
| Pin plan view and flip animation | `ui/properties/pins/` | none |

Build all of them except the pin views, which go in the table of `NOTES.md` as "Setup workspace, later".
The Simulation workspace must be a working page of `r3.html`, not a dead tab.

Rules for a chart: name each limit; one mark has one meaning; use a real number from `rivmap100` where a picture or the
source gives one, and mark sample data as sample data on the page.

## 2. Progress in the thumbnails

- `Generate All` and a simulation run show their progress IN the run order strip: waiting, generating, simulating, done,
  failed. A thumbnail gets its new picture when its own operation is done.
- The main 3D view keeps the last complete result until the full run is done. Then it changes one time.
- Show how to cancel, and what stays after a cancel and after a failure of one operation.
- Do not show a percentage that the engine cannot give. Read what the worker reports
  (`compute/worker.rs`, `state/simulation.rs`, `planning/web_ui_audit_2026-12-22/areas/A10_engine.md` and `A07_simulation.md`) and state in
  `NOTES.md` which states are real today and which need new engine data.
- State the per-operation stock picture as a requirement with a memory cost that nobody has measured.

## 3. Dependency lines

The present app draws one line per row in the left rail (`reference/tp_passes.png`). The facts are in
`crates/rs_cam_core/src/session/dependencies.rs` and `crates/rs_cam_viz/src/ui/toolpath_panel.rs:1541-1803`.

- Kinds: `Stock` (the material that the operations above left) and `Regions` (the rest regions of a source).
- States: `Ready` (solid), `Pending` (dashed), `Broken` (dashed, danger). Colour is not the only channel.
- A row that declares several edges draws the worst one today. The hover text names the source, the kind and the state;
  a click selects the source.
- A source can be more than one place away, and an operation can have no dependency.

Draw them in the horizontal strip. They must read at 4 and at 14 operations. Hover or selection of an operation shows its
full chain: what it needs, and what goes out of date when it changes. During a run the lines also explain why an
operation waits. During a reorder drag, show which lines the move breaks BEFORE the drop.

## 4. Corrections from the lead review of round two

- Depth/pass, Stepover and Stock to leave appear in the diagram and again in the fields. Show each value one time, if a
  person can still find and type it easily.
- The hover card covers the `Show` buttons and the Setup 2 counts. Put the view controls (`Show`, `Toolpaths`) with the 3D
  view, not in the run order panel.
- The tool hides a part of the cut. Let it fade when nobody edits the cut.
- The page shows feed in a chart of its own; replace that chart with the real two charts of the keep list.

## Proof

- An automated check of each control, each keep-list item, each dependency state, and each run state (run, cancel, one
  failure). No console errors. Contrast 4.5:1 or more for text. Sizes 1280, 1920.
- Pictures in `shots/`, named `r3_*`: passes, heights, linking, simulation, run in progress, chain hover, 14 operations.
  Look at each picture before you report.
- `NOTES.md`: a table with one row per keep-list item: where it is now, what changed in form, what information (if any)
  is not shown and why. Be honest about each loss.
- Do not edit a file outside `planning/web_ui_design_2026-12-22/`. Do not run cargo. Do not commit. No network addresses in
  the pages. The checks run headless; do not open windows on the operator's screen.

## Addendum, 2026-12-22: real data and current pictures

- `data/` holds real engine replies for `rivmap100` after a full generate and simulation at 0.2 mm: `get_safe_envelope_N`
  (limit lines and marks), `get_cut_trace` (runtimes, hotspots, spans), `get_tool_load_report`, `get_toolpath_lineage_N`,
  `list_toolpaths` (run states and dependencies), `get_diagnostics`, `inspect_machine`, `list_tools`, `inspect_stock`.
  N is the zero-based operation index. Some lists are capped; the fields `*_truncated` say which. Use these numbers.
- A histogram that no reply carries: read its shape from the picture and label it "shape from a picture".
- `sim_current_*.png` and `readiness_current.png` show the app with current results. `sim_0`, `sim_metrics*`,
  `sim_warnings`, `sim_navigate`, `sim_project` and `sim_deviation` show STALE results; use them for the stale state only.
- The engine already reports, for each operation, `run_state` = `done`, `ready`, or `waiting` with the source ids, and each
  dependency with `kind` and `state`. While `generate_all` runs, `generation_status` has a `plan` cursor and a `stage` that is
  null when an operation reports no stage. The full `rivmap100` run took about 33 s in total.
- Real job facts for the timeline: total 3:43:56; Scallop Finish takes most of it.
