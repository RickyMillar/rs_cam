# Run book on export: design

Operator request, 2026-11-23: "Can we make the run books generate on
export? Show the sim at each point. Give the tool with dimensions at each
tool change. The setups. Really clear renders with the model/stock in them,
of the 0 points at the start, on the bed. Use the machine setup and similar
to make the render."

The reference is the hand-made run book of the wanaka job
(`~/Downloads/wanaka21_2026-11-23_v45/RUNBOOK.html`). This feature makes
that page, with images, from the project state at export.

## 1. Where it lives

- Core owns the data, the images and the HTML: `rs_cam_core::export::runbook`.
  The GUI, MCP and the CLI call one function. So one project state gives one
  run book on every surface.
- The run book is output only. It reads the session and the export result.
  It applies no `Command`.
- The run book does not run inside `ProjectSession::export_program`.
  Previews and tests call that door, and a render costs time. Each surface
  calls `runbook::build` after its export, with the same inputs it gave the
  export.

## 2. Inputs (`RunBookRequest`)

| Field | Why |
|---|---|
| `exported: &ExportedGcode` | The program text and the K6 warnings. |
| `emitted: &[usize]` | The toolpaths the program emits (`ExportRequest::emitted`). |
| `sim_trace` | The trace the export read. It gives each op time. |
| `boundary_ids`, `checkpoints` | The checkpoints of the run. The GUI keeps them in the view, not in the session, so the caller passes them (the pattern of `rough_coverage_for_run`). |
| `program_file` | The name of the cut file, for the page and for the split files. |

`ExportedGcode` gets no new field. The CLI destructures it in
`rs_cam_cli/src/project.rs`, which another agent holds now.

## 3. The order of the program and the tool segments

- `gcode::program_order(session, emits)` is a new function. It gives the
  setups in order and the emitted toolpaths of each setup in program order.
  `arrange_phases_by_setup` now calls it. So the program and the run book
  read one order rule.
- Behaviour change (a fix): with one setup, the old `OneSetup` arm used the
  index order of the configs. A reorder changes only the setup's
  `toolpath_indices`, so the single-file program of a reordered one-setup
  project ignored the reorder, and the GUI per-setup door (setup order)
  disagreed with it. `program_order` now uses the setup order in both arms.
  Sentry: `a_reorder_in_one_setup_moves_the_program_and_the_run_book_runbook`.
- A tool segment is a run of toolpaths with the same tool id (not the
  T-number: T-numbers collide). The program builder fires a tool change on
  the same rule (`state.current_tool != Some(tool.id)`).
- The first segment has no `ToolChange` statement. A grblHAL post writes its
  M6 in the preamble (`{first_tool_change}`); other posts write a `LOAD:`
  comment. The sentry compares the T-numbers of the M6 lines with the
  segments and allows for this.

## 4. Times

The time of an op is `session::toolpath_cycle_time(trace, id, ..)` with the
trace of the request. This is the number every other surface shows. With a
trace from a machine with kinematics, the basis is `MachineModel` (the
trapezoidal integrator). The page prints the basis label beside each total.
"The export time" in the request means this number: the export itself
computes no time.

## 5. The frame of every image

Each setup image is in the program frame of that setup: the frame of its
G-code. So the work zero is the origin of the image.

- Stock-relative point to program frame: `SetupTransformInfo::stock_rel_to_local`
  for a flipped setup, the stock origin for an identity setup (the emission
  frame is world), then `SetupEvalContext::export_datum_shift`.
- The simulation mesh: `SimCheckpointMesh::build_mesh_at_stride` (new; the
  body of `build_mesh`) gives the stock-relative mesh. The run book maps it
  into the program frame of the setup of the segment. A flipped setup thus
  shows its presented face up.
- The model: world to stock-relative to the program frame.
- An obstacle is already in the emission frame (K1). It takes only the shift.
- The pins: the dowels stay in the spoilboard. Their stored XY is
  stock-relative, so each setup draws them at their stored XY.
- The Z0 text comes from geometry, not from the datum label. The page says
  "Z0 = stock top" when program Z0 is at the emitted stock top, "Z0 =
  table (stock bottom)" when it is at the stock bottom, else the distance.
  On wanaka `MachineTable` shifts nothing and `origin_z = 0`, so Z0 is the
  stock bottom. With a non-zero `origin_z` the page shows the real offset.

## 6. Render approach

- A CPU rasterizer exists in `export/fingerprint.rs` (the 6-view composite:
  barycentric z-buffer, per-pixel depth, supersample and box filter). The
  run book uses it. Its triangle, fill and downsample helpers become
  `pub(crate)`. No second rasterizer, no new dependency, no GPU in core.
- One orthographic view per image, from the front-right and above (the
  operator stands at -Y). Two-sided Lambert light, so a mirrored mesh still
  shades.
- The setup image: the bed, the stock (half transparent), the part model,
  the clamps (orange), the pins, and the zero triad (X red, Y green, Z
  blue). The triad draws last with no depth test, so nothing hides it.
- Text and dimensions are an SVG layer over the PNG. The core projects each
  label point with the same camera. The 5 x 7 glyph table has no lower case
  and no `=`; the SVG text uses the page font.
- The top view of a setup is an SVG drawing: the stock outline, the clamps,
  the pins with their coordinates, and the dimensions from the zero.
- The tool card has an SVG profile to scale: the cutting profile from
  `MillingCutter::profile_points` up to the flute length, the shank up to
  the stick-out (the holder face), and labels for each value.
- A simulation image per tool segment: the checkpoint after the last op of
  the segment, built at a stride that fits the image width, then dropped.
  One mesh is in memory at a time.

## 7. The machine bed

The machine profile has no table size. The image draws the bed as a plane
under the stock with a margin around the scene, and the caption says that
the profile holds no table size. No number is invented. Lead question: add
the travel (`$130`, `$131`, `$132`) to the profile?

## 8. The page

- One self-contained HTML file. The images are PNG data URIs inside SVG
  elements. Light and dark themes through `prefers-color-scheme`. One reading
  column; it reads on a phone.
- Sections: the job header (name, material, stock, machine, date, build),
  the files, the tool table, then each setup in order (header, zero, datum
  notes, clamps, pins, setup image, top view, then each tool segment: tool
  card, profile, ops with time, feeds and warnings, simulation image), the
  totals, and the known warnings grouped by id.
- Tick boxes per step; the ticks stay in the browser (`localStorage`, in
  try/catch).
- File: `<stem>.runbook.html` beside the cut file. One writer for every
  surface: `export::artifact_io::write_run_book_files` (`RunBook::write_beside`).
- Optional: one G-code file per tool segment in `<stem>_by_tool/`. Each part
  keeps the header lines, its own change block (M5, MSG, M6, M3), its moves
  up to the next change block (which starts with the retract to the program
  top), then `M5` and `M30`. A segment that keeps the tool across a setup
  (no M6) starts after the setup pause (`M0`) and gets a message line that
  the tool stays. A part ends before the setup pause block. The split runs
  only when the program has one M6 per tool change and one M0 per setup
  change; else the page says why no split exists.

## 9. Surfaces

- CLI: `project --emit-gcode` writes the run book beside the file. This is
  one call in `rs_cam_cli/src/project.rs`, which another agent holds. The
  lead adds it, or frees the file.
- GUI: the direct export, the wizard single file and the wizard per-setup
  folder write the run book beside each picked path. The save dialog runs
  off the frame, so the GUI re-runs the export door at the pick and writes
  the run book only when that program equals the text on disk (the single
  file, else one setup file); else a notice says why it wrote none.
- MCP: `export_gcode` writes the run book beside its path (one per setup
  file with `split_setups`), and the reply names it.
- The GUI and MCP run the run book as the core `Job` row `write_run_book`
  (lead review 2026-11-23): step (i) `runbook::prepare` on the frame loop
  (the facts and the owned scene inputs: frames, clamps, model and
  checkpoint `Arc`s), step (ii) `PreparedRunBook::finish` and the write on
  the Job lane (`execute_write_run_book`). The program write does not wait:
  a notice says the run book is on its way, a second says where it landed.
  The job takes no progress row and clears none. Viz: `io::export::
  run_book_args` (the view trace and checkpoints), `AppController::
  submit_run_book`, `controller/events/run_book.rs`. The CLI calls
  `runbook::build` (both steps in line).
- Each passes the trace and the checkpoints that it holds.

## 10. Cut from scope

- No print layout.
- The simulation images ghost the part model: the model, half transparent
  and blue, moved toward the eye by one display cell (orthographic: depth
  only). It shows where the stock is within one cell of the part, or below
  it; the wood shows where stock still stands above the part.
- No per-op images; one per tool segment.
- No new machine-profile key.
- The viz setup sheet (`io/setup_sheet.rs`) stays. It overlaps; the lead
  decides if the run book replaces it.

## 11. Tests

- `a_run_book_lists_every_setup_and_tool_change_runbook`: a small two-setup
  project (one flipped) with two tools. The run book names every setup in
  order; its segments follow the M6 lines of the G-code; each op time equals
  `toolpath_cycle_time` of the same trace.
- `the_run_book_zero_triad_is_where_the_camera_puts_it_runbook`: the image
  is not empty, and the pixel at the projected zero has the triad colour.
- One viz test: the GUI door passes the view checkpoints.
- Evidence (`#[ignore]`): a run on a project file named by an environment
  variable, for the wanaka check.

## 12. Status at hand-off (2026-11-23)

- Core, GUI and MCP: done. CLI: one call left in
  `rs_cam_cli/src/project.rs` (owned by another agent): after the write of
  the program, `runbook::build` with the session simulation's boundaries
  and checkpoints, then `RunBook::write_beside(gcode_path)`.
- The evidence run on the wanaka job gives 4 setups (the epoxy pour as a
  setup with no cut and its two stock changes), the tool order of the hand
  split in each setup, and 12 split files that match the 12 hand-split
  files one for one.
- The reference has hand-written cautions (feed override, T6 stick-out,
  checks after each setup). They come from the operator's analysis, not
  from the project state, so the run book does not write them.
