# Repair 6a: each warning reaches the program (G-HEADERWARN, C-6, C-9)

Base: `8e7d6c608`. Built, not committed.

## Status

- Each current finding of an emitted op whose id warns is in the export rows and in the G-code header, one time.
  One exception by the ruling of the lead: an id that a special gate owns follows that gate (see "The owner rule").
- No finding refuses. No move changes: 22 speed gate programs, 91 board programs, 9 special jobs and 11 clamp jobs have equal moves.
- The walk takes 137 ms on rivmap100 (base: 60 ms). Stage 6a-2 takes the repair of this time (see "Walk time").
- The test runs of the last version are complete. Each red test has a row in `triage.md` (see "Tests").
- `no_surface_matches_a_limit_p29_10` is red on the base, cause `ea7b5a6d3`. The lead takes it (see "Tests").

## What I built

1. `Gate::CurrentFindings` is the last gate of `Gate::ALL`. It walks the current findings of each emitted op.
2. `danger_to_act_on` in `session/verdict.rs` is the owner of the class. The verdict and the walk read it.
3. The walk passes its `&ToolLoadReport` to `diagnose_toolpath_with_report`. There is no second report.
4. `Gate::judges` states the ids that each special gate judges, and `Gate::owner_of` gives the owner of an id.
   `current_finding_row` skips an id that has an owner. `add_once` drops a row that comes a second time.
5. `project_findings` gives the project findings. The walk keeps those that concern an emitted op, its setup or its tool.
   There is no new holder sweep.
6. The gates `ToolKind`, `Feasibility`, `FluteOverreach` and `SimOutsideEnvelope` are deleted. `Gate::ALL` holds 14 gates.
7. The memo key (`session/export_memo.rs`) holds the model meshes (`ModelKey`), a new input of the walk.
8. The depth of a Chamfer comes from `chamfer_depth_mm`. The type is `DepthSemantics::OfTool(ToolDepth)`.
9. C-6: the new id `geom.obstacle_removed_cut`, `warn(Danger::Part)`. It gives the obstacle, the length, the first point and the holes.
   C-9: a drill hole with no stock over it gives `geom.selection_note` with the new cause `NoteCause::NoStock`.

The kept gates are `BuriedFace`, `CentreCutPlunge`, `CentreCutDescent`, `RoughLeftStock`, `HeightRefuses`, `GougeWarns`,
`GuiConfirm`, `StatedCutOverLimit`, `FeedAboveStated`, `FeedHeldAtFloor`, `NoCurrentResult` and the load gates.
Each has its own text or its own condition.

## The owner rule (lead decision A)

A special gate saw the finding. When it says no, the general gate does not overrule it.

| Gate | Ids that it owns |
|---|---|
| `HeightRefuses` | the five ids of `HeightOrderViolation::id` |
| `GougeWarns` | `safety.cuts_into_model` |
| `CentreCutPlunge`, `CentreCutDescent` | `safety.non_centre_cutting_plunge`, `safety.non_centre_cutting_descent` |
| `LoadRowRefuses` | `load.chipload.low`, `load.chipload.high`, `load.power.exceeds`, `load.deflection.exceeds`, `load.depth.exceeds`, `load.vendor_depth.exceeds`, the three `drill.*` ids that warn |
| `LoadUnmodeled` | the four `load.*.unmodeled` ids |
| `NoCurrentResult`, `StatedCutOverLimit`, `FeedAboveStated`, `FeedHeldAtFloor` | their `export.*` id |
| `GuiConfirm` | `project.rapid_collision`, `project.holder_collision` |
| `BuriedFace`, `RoughLeftStock` | `precondition.buried_face`, `geom.rough_left_stock` |
| `CurrentFindings` | none |

- `HeightRefuses` also owns the two feed plane ids. `refuses()` calls them "a caution only", so the header does not name them.
  No generator reads the feed plane (`compute/config.rs:472-490`), so it does not reach the motion. The lead accepted this.
- `load.max_depth.*` has no owner, so it comes.

### `GuiConfirm`: can its arm miss a true contact?

Inside the walk the skip hides nothing: the arm and `project_findings` read the same evidence and name the same ops.

1. A rapid hit with no toolpath: neither list names it. Only the total count holds it. A core run gives a toolpath to each hit.
2. **A true gap, on the base and now: queue row 6c.** The GUI and the CLI can make a holder check with the mesh sweep. That result
   belongs to the caller, not to the session. With no fresh simulation, the GUI says "Holder hits the stock", but the header has no
   line. The evidence, from the code:
   - GUI: `controller/events/compute.rs:1308` stores the count in `state.simulation.checks`.
     `state/simulation/playback_state.rs:381-405` makes `HolderCollisionCheck::Measured(count)` from it.
     `state/simulation/issue_triage.rs:252` gives it to the verdict, and `ui/preflight.rs:262` asks for the Danger click.
   - CLI: `crates/rs_cam_cli/src/project.rs:1428-1429` makes the sweep. Only the summary, the diagnostics and the triage read it.
   - Export: `session/compute/export.rs:358` calls `holder_checks_with_stock(Vec::new())` and accepts only `MeasuredOnStock(n)`.
     `export.rs:531` calls `evidence_with_holder_collisions(Vec::new())`. So the mesh result does not reach the export door.
   - `session/compute/measured.rs:91-105`: with no simulation, `holder_checks_with_stock` returns the input unchanged.
3. A drill op gets no holder row in either list, because `holder_checks_with_stock` skips it (`measured.rs:103`).
   `tool.reach_to_holder` covers a drill by its stick-out.

Cases 1 and 3 need no work. Case 2 is not repaired in this stage.

## Classes that changed (lead decision B)

| Id | Old | New |
|---|---|---|
| `drill.chip_welding.within`, `drill.peck_adequacy.within`, `drill.plunge_feed.within` | the warning id of the row | new ids, `INFO` |
| `project.air_cut_high` | warns, Part | `INFO` (`planning/feeds_contract_2026-11-03/PLAN.md` line 306) |
| `geom.tab_placement` | each tab note | warns for fewer tabs than asked and for an open path |
| `geom.tab_even_spacing` | `geom.tab_placement` | new id, `INFO` |

- **A number in the GUI changes:** the verdict no longer counts three false warnings on each drill op that is inside its limits.
- The doc of `project.plunge_class_load` no longer says that no export gate reads it (decision E). See open point 2.

## Differences from the brief and the order of work

- I wrote the sentry after the first code edits. I made the red run on the base copies of the five walk files afterwards.
- No advisor tool is available. I did not call the advisor.
- `frame_time_after_generate_g_frametime` is an ignored instrument. It asserts no time, and it needs an optimised build and
  the operator project. I did not run it. The walk table below is the evidence.
- A rise of a rapid over a clamp is not a lost cut. The first control of the sentry did not prove this, because its rapid was
  over the clamp already. The control now has a clamp at Z 25, higher than the rapid, and the injection turns it red.

## New header lines per id

22 speed gate programs and 91 board programs, against the base. No line is gone. No line comes two times.
This holds for the ids of the four deleted gates too. Their lines now come at the end of the header.

| Id | Lines | Programs |
|---|---|---|
| `geom.depth_beyond_stock` | 138 | 82 |
| `project.generated_empty` | 12 | 12 |
| `geom.selection_note` | 2 | 2 |
| `project.pin_tool_mismatch` | 2 | 2 |
| `geom.ramp_reach_clamp` | 1 | 1 |
| `geom.waterline_levels_below_stock` | 1 | 1 |
| `geom.waterline_part_unheld` | 1 | 1 |
| `project.pin_holes_drilled_twice` | 1 | 1 |
| `project.pin_wall_thin` | 1 | 1 |
| `project.alignment_pins_unkeyed` | 1 | 1 |

- Decisions A and B removed these ids from the first table: the three `drill.*` ids, `project.air_cut_high`, `load.depth.exceeds`.
- All 138 `geom.depth_beyond_stock` lines are in the board set, which repair 4 made to test cuts below the block bottom.
  A planned through cut stays a warning, one line for each op (decision D).
- The two `geom.selection_note` lines (`h3.nc`, `h3b.nc`, op `drill2`) are true. The pocket cuts 0.3 mm through the bottom,
  so no stock stands over the hole at X20 Y20, and the program does not drill it.

### C-6 and C-9 jobs

| Job | Before | After |
|---|---|---|
| `c6_dr_true` | "3 of 3 holes" | "2 of 3 holes", `geom.obstacle_removed_cut` for the hole at X9.500 Y17.000 |
| `c6_bo_true` | no line | `geom.obstacle_removed_cut`, 35.39 mm |
| `c6_dr_false`, `c6_bo_false` | no line | no obstacle line |
| `c9_at`, `c9_below`, `c9_through` | "1 of 1 holes" | "1 of 2 holes", `geom.selection_note` |
| `c9_fresh` | "2 of 2 holes" | "2 of 2 holes", no line |

I also added a clamp to 11 board jobs. `geom.obstacle_removed_cut` gives 15 lines in 9 programs.
**Base lines are gone there, in 3 programs** (`h3`, `h3c`, `off`; op `drill2`): `tool.reach_to_holder` and `tool.flute_overreach`,
each for a hole that the clamp removes. They were false on the base, because the program does not drill that hole.
The lead accepted this. The sentry part `a_hole_that_a_clamp_removes_gives_no_reach_line_g_headerwarn` states both sides:
a removed hole gives no reach line, and a hole that stays gives it.

## Id pairs that name one fact (decision C: no rule)

`project.generated_empty` comes beside the unmodeled load rows in 12 of 12 ops. It states the reason, so it stays.
The pair `load.depth.exceeds` and `project.sim_outside_envelope` is gone from the header.

## Walk time (release build, held simulation, 9 repeats)

| Project | Emitted ops | Base walk | New walk | Memo hit |
|---|---|---|---|---|
| rivmap100 | 4 | 60.5, 58.2 ms | 137.2, 131.8 ms | 14 to 52 us, no change |
| rivmap100_tiered_finish | 4 | 63.8, 79.2 ms | 135.4, 138.9 ms | same |
| wanaka `base.toml` | 2 | 41.7, 43.2 ms | 90.6, 98.8 ms | same |

Each cell gives the medians of two runs.

Count of walks (temporary viz test, now removed; 3 repaints of 6 readers after each step): one walk for each changed input.
One edit gives 1. A new result gives 1. A new simulation gives 1. So edit, Generate and Simulate give 3. A repaint gives 0.
A dragged value gives one walk for each frame that changes it.

What the extra time does: the general gate makes the full diagnosis of each emitted op (`diagnose_toolpath_with_report`). The base walk
did not do this. This is from the code; **no profile gives the split.** Within one walk, the general gate makes the diagnosis of
each op one time. `verdict_findings` makes the same diagnosis again, outside the walk.

The increase is over the 50 ms mark of the lead. Stage 6a-2 takes it: first a profile, then one owner of the diagnosis for both readers.
This stage holds no memo of the diagnosis.

## Injections

First version, with the five walk files of the base: 2 passed, 8 failed.

Last version, `each_warning_reaches_the_program_g_headerwarn`. The sentry had 13 tests in this run; it has 15 now.

| Injection | Red tests |
|---|---|
| the general gate ignores the owners | 3 |
| drop the general gate | 8 |
| read `INFO` ids too (both guards off) | 3 |
| read ops that are not emitted | 1 |
| read the chamfer width as its depth | 1 |
| an exact through cut warns | 1 |
| count a rapid that rises over the clamp | 1 |
| report with the clamp disabled | 2 |
| do not filter the holes under a clamp (`drill_op()`, run with 15 tests) | 2, the clamp part is one of them |
| drop the rule for repeats | 0 here; 1 in the unit test `each_id_that_warns_has_an_owner_or_passes_the_gate_g_headerwarn` |

- With the owner rule, no job of the sentry gives an id two times. So only the unit test holds the rule for repeats. The lead accepted this.
- The first `emitted` run was not valid, because two batches overlapped. I ran it again alone, and it is red.

## Expected values and texts that changed

No golden changed.

| Where | Old | New | Why |
|---|---|---|---|
| `Gate::ALL` | the four gates above | 14 gates, with `CurrentFindings` | the general gate replaces them |
| Row text of the old `ToolKind` gate | no prefix | `Toolpath '<name>': ` | it now has the one row form |
| Auto Bottom Z of a Chamfer, setup sheet too | the width as the depth | the depth of the tip | the old value was wrong |
| Drill hole count | counts holes that are not drilled | counts drilled holes | C-6 and C-9 |
| `diagnostics/tests.rs` (drill rows inside the limit) | the `drill.*` ids | the `.within` ids | decision B1 |
| `a_profile_leaves_radial_stock_p35`, `a_project_curve_keeps_within_the_flute_length_p35g` | read `geom.tab_placement` | read each `geom.tab_` id | decision B3 |
| `findings_transport_join_h21`; the files with a `DrillOp` literal | - | the new field | the types have new fields |

## Breaks

- `Gate::ToolKind`, `Feasibility`, `FluteOverreach` and `SimOutsideEnvelope` do not exist now.
- `DrillOp` has the new field `holes_left_out`. `ToolpathStats` and `GenerationFindings` have `obstacle_removed_cut`.
- `NoteCause` has the new variant `NoStock`. `DepthSemantics` has the new variant `OfTool`.
- `NoteKind::TabRemark` is replaced by `TabsMissing` and `TabsEven`.
- `default_depth_for_heights` takes the tool.
- `ResolvedHeights` has the new field `op_depth`.

## Tests

### Last version (decisions A to E)

| Run | `test result:` |
|---|---|
| Sentry | `ok. 15 passed; 0 failed` |
| Core `--lib`, filters stock, gcode, diagnostics, session, compute, selection, ops, tool_load, trace | `FAILED. 1461 passed; 3 failed; 2 ignored` |
| Core `--test`, the 20 changed files | 19 files ok; p35g `FAILED. 3 passed; 1 failed` |
| Core `--test`, 9 more files that read the same ids or gates | 8 files ok; K6 `FAILED. 2 passed; 1 failed` (the ramp test) |
| Cli, all 22 test files | 22 files ok |
| Mcp | `ok. 43 passed; 0 failed` |
| Viz `--lib` | `ok. 778 passed; 0 failed; 3 ignored` |
| Viz `--test`, run by the lead, 217 programs | 215 ok, 2 red |
| Clippy, the full lint command | exit 0 |
| `rustfmt --check`, each changed file | clean |

The core full gate did not run. After the sentry part for the clamp failed the first time, I changed its fixture: the 5 mm clamp was in
the way of the holder of the trace, so the trace truly lost a cut. The clamp is 1 mm high now. After the program checks of the lead (code of 07:07),
only one comment under `src/` changed (`trace/narrate.rs`, "(P5, Info)" to "(P5)").

A mistake of mine: a script call with no test name ran the whole viz test crate and wrote 217 executables (45.5 GB). A second such
call started `cargo test -p rs_cam_core` with no `--lib`; it stopped with "No space left on device". The lead deleted those files.

`target/release/rs_cam_cli` is built from the final tree.

### First version (before the decisions)

Cli and mcp: 25 result lines, each ok. Core `--test`: 73 files, green but for the reds below. Clippy, the full lint command: exit 0.

### Red, in the triage list or in the report of repair 4

- `compute::simulate::tests::column_deviations_pointwise_against_flat_model`
- `planner_sim_dexel_parity_contour_parallel_world_stock_declared`, `planner_sim_dexel_parity_geodesic_adaptive_world_stock_declared`
- `every_op_conforms_w4::check6_every_schema_default_round_trips_and_every_driver_field_is_refused` (first version)
- `a_project_curve_keeps_within_the_flute_length_p35g::the_switch_lifts_the_tool_out_of_the_flute_overreach_p35g`
- p35f: `a_split_is_cut_piece_by_piece_with_a_warning_p35f`

### Other red tests

The causes of these three are in `planning/green_gate_2026-12-23/triage.md`, section "Three more red tests (lead check, 2026-12-24)":
the K6 ramp test, the readiness test (viz) and the STEP outline test. This change causes none of them.

The same section of `triage.md` holds a row for this one too: `no_surface_matches_a_limit_p29_10` (viz) is red on the base, cause `ea7b5a6d3` (the browser UI). It names
`crates/rs_cam_viz/src/web/load.rs:36` to 47. The lead takes it.

## Open points

I repaired none of these in this stage. The lead asked for the risk of points 1, 2, 3 and 5. The answers are from the code, not from a run.

| Point | Wrong part or broken tool? | Row of `QUEUE.md` |
|---|---|---|
| 1 | No, not by itself | none necessary |
| 2 | **Yes, both** | row 6d |
| 3 | No, a false line only | row 9 (reports near a clamp) |
| 5 | **Yes, a wrong part: a hole is missing** | row 6e |

1. `tool.stickout_shorter_than_flute` warns, but the header does not name it, because `verdict_findings` does not read it. It is a
   notice about the tool data ("A real set-up", `diagnostics/ids.rs:551-555`). The danger that can follow is a holder contact.
   `tool.reach_to_holder` and `project.holder_collision` name that contact in the header, with the limit of row 6c.
2. Five ids come only from the triage (`stock/sim_triage.rs:65-71`): `project.crosses_standing_material`, `project.entry_load`,
   `project.link_cuts_stock`, `project.plunge_class_load` and `project.rough_leaves_islands`. The app shows them after a simulation. The
   header does not. A link through stock or a high entry load can break a tool. An island that stays can give a wrong part.
3. When a clamp or an opening removes every hole of an op, `geom.depth_beyond_stock` and the `drill.*` rows can still come. They
   judge a cut that the program does not make.
4. `geom.obstacle_removed_cut` does not see the area that Pocket, Face, Zigzag, 2D Adaptive and the 3D finishes plan around.
5. The clip to the machining boundary can drop a drill hole with no message. A Drill is clipped and a Pin Drill is not
   (`session/compute.rs`, `clip_and_split_entries`). The clip writes no finding for a part that it removes. `drill_op()` filters
   by the obstacles only, so the hole count, the drill gates and the simulated stock can still hold that hole. This is the
   same fault that C-6 had for a clamp.
6. The item state of a hole with no stock still says "cut" in the GUI (`selection_status`).
7. The `geom.selection_note` text ends with "The other items are cut", also when the op cuts no other item.
8. A Chamfer on a STEP edge has the top Z of the edge, but the depth rule measures from the depth base.
9. `geom.tab_placement` keeps `Severity::Info`, although its id warns. The class owner reads the id only.
10. The mesh sweep of the holder does not reach the export (`GuiConfirm`, case 2; queue row 6c).
