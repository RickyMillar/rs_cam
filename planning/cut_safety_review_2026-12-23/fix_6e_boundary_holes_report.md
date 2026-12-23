# Repair 6e: a machining boundary drops holes with no message (G-BOUNDARYHOLE)

Base: `c908adf2e`. Built, not committed.

## Status

- A hole that the boundary takes out of a Drill or a Bore gives the warning `geom.selection_note`, with its X and Y in the setup frame.
- The drill view leaves the same hole out. The count says "1 of 2 holes", and the simulation keeps the wood there.
- No move changes: 253 of 253 program files are identical to those of `c908adf2e`, byte for byte.
- One test that I ran is red. It is in `triage.md` and it was red before this repair (see "Tests").

## The job of the lead (`h3b.toml`, holes at X-10 Y20 and X20 Y20)

| Boundary offset | Holes drilled | Count before | Count after | New header line |
|---|---|---|---|---|
| off | 2 | 2 of 2 | 2 of 2 | none |
| -10 mm | 1 | 2 of 2 | 1 of 2 | `(WARNING Part geom.selection_note drill2: Some selected items are not cut)` |
| -20 mm | 1 | 2 of 2 | 1 of 2 | the same line |
| -24 mm | 0 | 2 of 2 | 0 of 2 | the same line |

## What I built

1. `compute/execute/boundary_loss.rs`: `HolesBeforeClip::of` lists the holes that the moves cut before the clip.
   `record_lost` records one `NoteCause::OutsideBoundary { at }` for each hole that has no cut after the clip.
2. `JobPhases::clip_and_split_entries` calls both, in the boundary branch only. A Pin Drill does not enter that branch.
3. `JobPhases::drill_op` leaves the recorded holes out and adds them to `holes_left_out`, before the obstacle rule.
4. The text gives the count and the places. With more than 5 lost holes it gives the first 5 and the count.

## Difference from the design

The design tests the XY of each hole against the area of the clip. The code compares the moves before and after the clip.
A second area test can disagree with the clip, and for a Bore it does (see open point 1). The measure on the moves cannot.

## Answers to the six points

1. The place: done. Example: "2 holes are not cut: they are outside the machining boundary. In the setup frame: X-10.000 Y20.000, X20.000 Y20.000."
2. One reason for each hole: tested with a clamp, with no stock, and with a repeated hole.
   With the boundary on, the clip also leaves out the obstacles. A hole under a clamp then gets the boundary note and no obstacle row.
3. "The other items are cut": when the op has no cutting move, the text now says "The operation cuts no item."
   The base job `h3b` had the wrong text too, with no boundary loss. Its runbook is the only one that changes.
4. `project.generated_empty` does not come at -24 mm. Drill kinematics are exempt (`session/compute/diagnostics.rs:1445`).
   The header shows the line of the table and `geom.depth_beyond_stock`. The header line says "Some", also when no hole is cut.
   The full text is in the runbook and in the finding, not in the header.
5. Bore: the boundary dropped a bore with no message too. The same measure covers it.
   A Bore that loses every hole already refuses with `GeneratedEmpty`. I did not change that.
6. No move changes: see "Programs".

## Programs

22 speed gate jobs (rivmap100 included) and the board jobs, `cli` of the base against `cli` of this tree: 253 `.nc` files, 40.5 MB, all identical.
The result files differ in time stamps, in the build name, and in the one text of point 3.
I did not measure the generation time. Ops other than Drill and Bore return from `of` before they read a move.

## Injections (sentry `a_hole_outside_the_boundary_is_named_g_boundaryhole`, 8 tests)

| Injection | Red tests |
|---|---|
| The drill view keeps the lost holes | 6 |
| No note is recorded | 7 |
| The measure is reversed | 7 |
| The rule applies to a Pin Drill | 1 |
| A hole with no cut before the clip counts as lost | 1 |
| The text always says "The other items are cut" | 1 |
| A repeated hole counts two times | 1 |
| The text names 50 places | 1 |
| `holes_left_out` counts a lost hole two times | 6 |
| The Bore band starts at 0 | 1 |
| The measure skips a Bore | 1 |

After the injections I added two checks to the sentry: a bore on the edge that loses all its arcs, and no `project.generated_empty` row.
I did not run an injection for these two.

## Tests

- Sentry: 8 passed.
- Core, by name, all green: `a_bore_cuts_the_stated_size_p6_6` 5, `a_drill_drills_only_the_tool_size_p6_5` 10,
  `each_warning_reaches_the_program_g_headerwarn` 15, `findings_transport_join_h21` 3, `open_paths_are_never_chord_closed_p1` 6,
  `pin_holes_ignore_the_boundary_d2` 2, `selection_refusals_name_the_item_p2_4` 28, `a_collapsed_boundary_refuses_g_boundcollapse` 2,
  `a_drill_hole_is_cut_once_g_drilltwice` 4, `a_retired_boundary_source_is_named_p2_5` 1,
  `an_obstacle_keep_out_is_cut_after_the_boundary_offset_g_keepout` 8 (1 ignored), `boundary_clip_escape_f1` 4,
  `drill_flip_removal_g_drillflip` 5, `drill_op_step3` 8, `drill_pick_emission_frame_g_drillpick` 4,
  `drill_picks_resolve_to_targets_g_drillpickstale` 6, `gate_population_vacuity_xvac` 9, `pin_holes_are_drilled_by_size_r1` 6,
  `pindrill_emission_frame_g_pindrill` 2.
- Core with `--features step`: `a_pocket_cuts_past_open_sides_opensides` 6, `a_step_chamfer_stops_short_of_a_wall_chamferclear` 6,
  `a_mesh_model_gives_its_part_outline_ra` 7 passed, **1 failed**: `the_default_mesh_profile_cuts_the_outline_to_the_bottom_ra`,
  "a cutting sample lies 2.997715075063226 mm from the part". My log from before 6e has the same number.
  `triage.md:250` lists the test, but it states 2.990 mm.
- Core `--lib`, filtered (selection, obstacle, boundary, drilling, generated_empty, session::compute, toolpath_stats, diagnostics): 325 passed, 1 ignored.
- Viz: `show_me_frames_the_items_p4_4` 2, `the_pocket_open_paths_row_p6_7` 2, `the_selection_colours_live_in_colors_p4_4` 3, `--lib selection` 36.
- The workspace clippy command: 0 warnings in our crates. `rustfmt --check`: clean on each changed file.
- Not run: the full core `--lib`, the full viz `--lib`, MCP, the core full gate.

## Breaks

- `SelectionNoteFinding::message()` is now `message(cuts: bool)`.
- `NoteCause` has the new variant `OutsideBoundary { at }`.
- Two tests have a new match arm and pass `true` to `message`. No expected value changed.

## Open points (not repaired)

1. **A bore on the boundary edge can be cut in part with no warning.** The clip keeps an arc only when both of its ends are inside
   (`geometry/boundary.rs`). In the sentry, a 10 mm circle at 10 mm with the edge at 9.5 mm keeps 3 of its arcs.
   The program then ramps down a part of the circle to Z-3.875 and leaves the rest. No note names it.
2. By the same documented rule, an arc with both ends inside and its middle outside is kept whole. I did not make a job that shows it.
3. A Bore hole with no stock over it gives only a log line, no finding.
4. At -24 mm the header still says `geom.depth_beyond_stock` ("Cuts below the stock") for an op that cuts nothing.
5. The header line says "Some selected items are not cut" when no item is cut. The headline is one fixed text for each id.
