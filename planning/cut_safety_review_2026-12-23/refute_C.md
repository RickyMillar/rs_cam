# Refutation of findings_C (2026-12-23)

I tried to disprove nine findings. Two fall (C-4, C-9 as a cutting error). Two are smaller than stated (C-5, C-7).
Five stay. C-3 is wider than stated in one part. Marks: [C] read in the code, [M] measured by me, [I] inferred.

| Id | Verdict | Severity | Reason in two sentences |
|---|---|---|---|
| C-1 | STAYS, latent | part, tool | My two-setup job drills to Z-6 in the top setup and to Z11 in the bottom setup, for the same datum `table` and the same G54; 11 is correct for both. No saved project has `table` with `origin_z` not 0, but each new 2D job from a flat drawing has it. |
| C-8 | STAYS | tool | My profile that leaves the stock gets `G0 X-9.000 Y33.000 Z-19.000`, 2.0 mm below the stock bottom, with no earlier cut at that depth. It needs `from_remaining_stock`, a cut below the stock, and a place outside the stock. |
| C-3 | STAYS, wider in one part | part | The pin op drills the same three XY places in all 16 of my frames, and only top/0 is correct; the plain drill is correct in all 16. A `bottom`/0 setup with an asymmetric pattern is also wrong, and 7 tracked project files have that form. |
| C-2 | STAYS | part, a false text | The program is equal for five XY choices, but the run book tells the operator to zero at the chosen place. No surface says that the choice does not move the program. |
| C-6 | STAYS | part, a missing report | The motion is correct and wanted (K1): a clamp must win. The lost cut has no report, and `summary.json` counts 3 of 3 holes when the program drills 2. |
| C-5 | STAYS SMALLER | part, tool; two posts only | The G-code is as stated, and no message tells the operator to supply the length offset. The posts rely on the native `M6` on purpose, a tool-change macro can apply the offset, and no project in the repository uses these posts. |
| C-9 | FALLS as a cutting error | report only | The doc of `drill_hole_columns` states the rule on purpose, and it is correct for a through hole. The missing report is the same class as C-6 and goes with it. |
| C-7 | STAYS SMALLER | quality | An arc leaves the path by less than the stated tolerance, as its help text says ("deviation budget"). The one defect is that a project file or MCP can hold a value that the GUI refuses. |
| C-4 | FALLS | none | `retract_z` is an absolute Z, and a test forbids a static range on such a field. The motion goes up, away from the work, to the height that the user typed. |

## Recommendation

1. Correct C-8 first: one function decides what is air, and the fault is a rapid into the board.
2. Correct C-3 and C-1 next, each at its owner (`pin_holes_in_emission_frame`, `export_datum_shift`).
3. Correct the text for C-2. Do not move the program.
4. Add one report for a cut that is left out (C-6 and C-9). Add a warning for C-5; the `G43` needs an operator ruling.
5. Do nothing for C-4. C-7 can wait.

## Changes, in the order I recommend

### 1. C-8: a place below the stock is never air

- Change: `dressup/air_cut.rs`, `sample_is_air_for_tool`. A sample with `z < stock.stock_bbox.min.z` is not air.
  The compare is strict, so a pass at the exact stock bottom does not change. The filter then keeps the fed move.
- Owner: `sample_is_air_for_tool` (all paths of `filter_air_cuts` ask it). Do not put the rule in each operation.
- Before the edit, check two points that I did not measure:
  - `stock_bbox` and the sample are in the same frame for a turned setup;
  - `rapid_to_entry_top` in `dressup/entry_descent.rs` has no second copy of the rule.
- Changed motion: a second op that cuts only the board through an open slot is now kept and fed. Today the filter drops it.
- Tests that can move: `src/dressup/tests.rs` (`filter_air_cuts_*`), `air_filter_tool_aware_s3`,
  `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`, and a golden with a through cut and remaining stock.
- Sentry: a profile that leaves the stock on one side, floor 2.0 below the stock, `from_remaining_stock`. No `G0` ends
  below the stock bottom. It is red today.
- Injections: compare with `max.z`; test only the target and not the swept path; remove the limit; subtract the
  tolerance on the wrong side so that a pass at the exact bottom changes.
- Operator ruling: not necessary. The lead states the changed motion.

### 2. C-3: the pin drill turns the pins with the setup

- Change: `compute/execute/drilling.rs`, `pin_holes_in_emission_frame`. Add the argument
  `transform: Option<&SetupTransformInfo>`. `Some(info)` maps each pin with `SetupTransformInfo::stock_rel_to_local`
  (`compute/transform.rs`). `None` keeps `+ stock_bbox.min`. The extra holes stay as they are (the frame door moved them).
- Its three callers must all pass the transform: `generate_alignment_pin_drill`, `build_drill_op_for_config` (same file)
  and `pin_drill_holes` (`session/pins.rs`). `ExecutionContext.setup_transform` already holds it.
- Correct the doc of the function: "a provable no-op for a non-identity one" is false. The frame is zero-rooted, but it is
  also turned.
- `PIN_DRILL_NEEDS_TOP_SETUP` (`rs_cam_viz/src/controller/events/pins.rs`) says that the holes are not turned. Change that
  text. The rule "create the op in the first top setup" can stay as the recommended place.
- Tests that must change: `pindrill_emission_frame_g_pindrill::a_flipped_setup_pin_translation_is_a_no_op` asserts the
  wrong rule. `controller/tests/undo.rs` reads the constant.
- Tests that can move: each test that generates the pin drill of the wanaka fixtures in the list below.
- Sentry: three pins with no symmetry and a drawing with circles at the same places, 8 frames. The XY set of the pin op
  equals the set of the plain drill op. It is red today in 7 frames.
- Injections: drop the transform; add the stock origin after the transform; transform the extra holes too; correct the
  generator but not `pin_drill_holes`.
- Operator ruling: not necessary for the frame. The lead ruling of 2026-10-12 (C7 in
  `planning/alignment_pins_review_2026-10-12/REVIEW.md`) already calls the present rule incorrect for such a pattern, and it
  guards only the GUI button. State that the program of the 7 files changes.

### 3. C-1: the table datum puts Z0 on the table

- Option A, the program follows the datum (recommended). `SetupEvalContext::export_datum_shift`
  (`session/eval_context.rs`): `MachineTable => -self.heights_stock_bbox.min.z`. `FixedOffset` and `Manual` stay 0,
  because the program cannot know their Z0.
  - Saved projects: no program moves. All 223 projects with `table` have `origin_z = 0` [M].
  - `setup_file_header` (`rs_cam_viz/src/io/export.rs`): remove "(NOT applied to coordinates)" for the table.
  - Correct the comment in `export_datum_shift` and the module note in `gcode/mod.rs`. Retracts now take the larger of
    the program Z and `safe_z`, so the reason in that comment is old. One raw literal stays: the dry-run height
    (`clamp_dry_run_z`, `gcode/wizard_overlay.rs`). Resolve it above the emitted stock top, or a dry run cuts the stock.
- Option B, the text states what the program does. The header takes its Z text from `ZeroHeight`
  (`export/runbook/frame.rs`), which already gives a true text per setup.
  - Saved projects: no change.
  - The fault stays: one G54 has two different Z0 heights in one program, and the user chose "table".
- Reason for A: the note `planning/machine_run_and_datum_2026-09-07.md` lists "wire `MachineTable`" as the open next step.
  The operator ruling of 2026-09-07 makes the datum a property of the setup. A new ruling is not necessary; the lead
  states the changed program.
- Tests that can move: `export_datum_setup_frame`, `gcode_validator_reads_the_emission_frame_r11`,
  `a_run_book_lists_every_setup_and_tool_change_runbook`; viz `wizard_e2e`, `export_parity_core_vs_gui_p0`.
- Sentry: stock with `origin_z = -17`, thickness 17, setups top and bottom, both `table`, both holes 6 deep. Both holes
  end at Z11 in the G-code. It is red today (Z-6 and Z11).
- Injections: return 0 for the table; use `max.z`; shift only the turned setups; leave the dry-run height raw.

### 4. C-2: the text states where X0 Y0 is

- Option A, the text (recommended). The run book, the setup sheet, the drawn zero mark and the setup page state the true
  place: X0 Y0 is the front-left corner of the stock as it lies in this setup. The `xy_method` stays only as the method
  that the operator uses to find that corner.
  - Owner: one function beside `ZeroHeight` in `export/runbook/frame.rs`, from the geometry. Its readers are
    `export/runbook/html.rs` (two places), `rs_cam_viz/src/io/setup_sheet.rs`, `web/setup.rs` (`marked_zero`) and
    `app/gpu_upload/reference.rs`.
  - Saved projects: no program moves. The text changes for 871 setups with `pins`.
- Option B, the program follows the datum. `export_datum_shift` moves X and Y to the centre or the corner.
  - Saved projects: no project uses `center` or another corner, so none moves. For `pins` the program has no defined
    zero place, so that choice still needs the text.
  - Caution: two setups with different choices in one file then have two XY zeros on one G54. The commit `b252e2ceb`
    left XY out for this reason and asks for a guard across the setups first.
- Tests that can move: the run-book text test, the setup-sheet tests, the tests of the drawn mark.
- Sentry: five XY choices, one job. The text names the corner where the G-code has X0 Y0, in each. It is red today.
- Injections: print the label of `xy_method` as the zero place; draw the mark at the selected corner; use the world
  corner in a turned setup.
- Operator ruling: necessary for option B only.

### 5. C-6 and the report part of C-9: name a cut that is left out

- Change A: `clip_walk` (`geometry/boundary.rs`) counts the fed length that it replaces with a lift. `Clipped` returns it.
  `clip_annotated_to_obstacles` has the callers in `session/compute.rs`, which put it on the result.
- Change B: `drill_hole_columns` returns the holes that it drops, not only a log line.
- Report: one new warning, for example `geom.obstacle_removed_cut`, `warn(Danger::Part)`, with its `Gate`
  (`diagnostics/consequence.rs`) and its arm in `export_warnings`. It names the op and the place. A dropped hole with
  no stock uses the existing `geom.selection_note` ("Some selected items are not cut").
- `summary.json` must count the drilled holes against the selected holes.
- Limit: Pocket, Face, Zigzag, 2D Adaptive and the 3D finishes plan around the clamp before the clip. This change does
  not see their lost area. `FEATURE_CATALOG.md` (K1) states that behaviour, but no text states the size of the loss.
- Tests that can move: a count of `Gate::ALL`, `a_job_with_each_finding_exports_and_names_it_k6`,
  `the_summary_names_each_finding_k6`, `a_lift_rises_to_the_plane_only_over_a_clamp_k3`, `every_op_conforms_w4` check 8.
- Sentry: three holes, one in the clamp zone. The warning names one hole and the summary says 2 of 3. It is red today.
- Injections: count a rapid that rises over the clamp as a lost cut; report with the clamp disabled; drop the gate.
- Operator ruling: not necessary. It only warns.

### 6. C-5: state the length offset for LinuxCNC and Mach3

- First step, no ruling: an export warning for a program with two or more tools on these posts. Text: "This program does
  not apply the tool length. Your M6 macro must do it." Put the fact in the post file, so that `export_warnings` reads it.
- Second step, an operator ruling: add `G43 H{tool_number}` after `M6 T{tool_number}`, and an `M6` for the first tool.
  Caution: with an empty tool table or a touch-off for each tool, `G43` can apply a wrong length. We have no controller to
  test it.
- Tests that can move: `gcode_validator_baseline`, `gcode_emulator_validation`, the post tests in `gcode/mod.rs`,
  `emitter.rs`.
- Sentry: two tools on each post. The warning is present for `linuxcnc` and `mach3` and absent for `grbl` and `grblhal`.
- Injections: warn for one tool; warn for `grblhal`; read the post name in place of the post field.

### 7. C-7: one range for `arc_tolerance`

- Change: move the ranges of `dressup_range` (`rs_cam_viz/src/ui/properties/linking_dressup.rs`) into
  `DressupFieldDef` (`compute/config.rs`). The GUI, MCP and the project load then read one range. This is an
  architecture item, not a safety item. It can wait.
- Decision for the lead: a saved value out of the range warns or refuses at load. No saved project was checked for this.
- Sentry: MCP refuses `arc_tolerance = 5`. Injections: keep a second table in the GUI; apply the range only in MCP;
  leave out `segment_merge_tolerance`.

### No change: C-4

### Gates and stop rules

- After each change, run its sentry, the named tests, core `--lib` and viz `--lib`, then clippy. Do one change at a time.
- Stop if a program of a tracked project moves for C-1, C-2, C-6 or C-7. My scan says that none moves for C-1.
- Stop if C-3 moves a program with a symmetric pin pattern, or a pin op in a top/0 setup.
- Stop if C-8 changes a job that has no cut below the stock bottom.
- Stop if a new report blocks an export. A finding only warns.

## Project files with an affected setting

I read 945 TOML files: 839 projects, 1753 setups [M].

- C-1: none. `table` is in 223 projects (144 tracked), and each has `origin_z = 0`.
- C-2: no project has `center` or a corner that is not front-left. 871 setups in the same 223 projects have `pins`; the
  run book tells the operator to zero at the "Alignment Pins". Only the text is affected.
- C-3: 173 `bottom`/0 setups have a pin drill, and none has a turned one. The pattern is symmetric in 30 tracked files,
  so the holes are correct there. These 7 tracked files have an asymmetric pattern (and 27 files that are not tracked):
  - `planning/airrun_2026-06-01/wanaka.toml`
  - `planning/feed_modulation_calibration/bench_batch_2026-05-27/wanaka_full_tuned_agent_experiment.toml`
  - `planning/feed_modulation_calibration/bench_batch_2026-05-27/wanaka_full_tuned_pre_agent_experiment.toml`
  - `planning/feed_modulation_calibration/bench_batch_2026-05-27/wanaka_staydown_off.toml`
  - `crates/rs_cam_core/tests/fixtures/wanaka_airrun_2026-06-01_bb713634.toml`
  - `crates/rs_cam_core/tests/fixtures/wanaka_2026-08-16_afc6ecd4.toml`
  - `crates/rs_cam_core/tests/fixtures/wanaka100/wanaka_full_tuned.toml`

  Their pins are at (2.5,2.5) and (137.5,147.5) on 140 x 150. The program drills there. The correct places in the
  flipped setup are (2.5,147.5) and (137.5,2.5) [I, by hand]. The app already warns that these pins do not survive the
  flip, so the job was not usable before.

## Evidence (for the lead)

All jobs are my own: `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/refute_C` (`gen.py` and one script per
finding). Stock 64 x 38 x 17, stock bottom at Z-17, unless a row says another value.

### C-1 (`c1.py`)

Hole A in a top setup, hole B in a bottom setup, both 6 deep. Correct tip above the table: 17 - 6 = 11.

| Datum | `origin_z` | A | B |
|---|---|---|---|
| `table` | -17 | Z-6 | Z11 |
| `table` | 0 | Z11 | Z11 |
| default | -17 | Z-6 | Z-6 |

The error is the full `origin_z`. The export gives no warning. The run book says for A "Z datum: Machine Table. Z0 is the
stock top.", which contradicts itself but gives the true height. The false text is the header of the per-setup files:
"Z0 = machine table / spoilboard -- zero Z there" [C, not run]. `StockConfig::update_from_bbox` sets
`origin_z = bbox.min.z - z` for a flat drawing [C].

### C-8 (`c8.py`, `c8b.py`)

| Job | Result |
|---|---|
| profile, remaining stock, 2.0 below the bottom | line 127 `G0 X-9.000 Y33.000 Z-19.000` |
| the same, 0.4 below | `G0` to Z-17.4 |
| the same, floor at the bottom | no `G0` below the bottom |
| the same, `fresh` stock, 2.0 below | no `G0` below the bottom |
| second op, 1.8 deeper in the same open slot | the op has no cut |

Cause [C]: `is_in_air` says "Empty ray or off-grid = definitely air", at each depth. The log has no warning.
Best argument against: the user asked for a cut below the stock, so a board must be there. That argument makes the
finding stronger, because the tool then enters the board at the rapid rate.

### C-3 (`c3.py`)

Pins (9,7), (52,12), (23,31). Faces top and bottom, turns 0, 90, 180, 270, two stock origins: 16 jobs. The pin op drills
the same three places in each job. Example top/180: correct is (55,31), (12,26), (41,7), and the plain drill op gives it.

Messages: top/90, top/180 and top/270 give none. `bottom`/0 and `bottom`/180 warn that the pins do not survive the flip.
`bottom`/90 and `bottom`/270 say that the pins are not judged. No message says that the pin op drills at a wrong place.

### C-2 (`c2.py`)

Default, `center`, back-right, back-left, `pins`: the holes are at (13,9), (41,27) in the top setup and at (13,29), (41,11)
in the bottom setup, for each choice. The run book says "Zero XY: Center of Stock." or "Corner Probe (Back-Right)". An
operator who follows it gets an error of 32, 19 or 64, 38. The pictures of the run book mark X0 Y0 at the true corner.

### C-6 (`c6.py`)

Clamp X-10 to 6, Y12 to 22, clearance 2.

- Drill, radius 2.5, holes (9.5,17), (30,17), (50,30): the program has the last two. With the clamp disabled it has three.
- Bore, 4 mm tool, circle of radius 3.5 at (10,17): the tool centre runs X10.02 to X11.50 in place of X8.50 to X11.50.
- Text: `summary.json` says "3 of 3 holes" for the drill. The run book lists the clamp only. The bore gives one "act on"
  row about a fed link that removes 6.00 mm at (10.1,17.0). It does not name the clamp or the lost cut, and it is absent
  when the clamp is disabled.

Against: `FEATURE_CATALOG.md` (K1) states that each op keeps the tool out of the obstacle. It does not say that the cut is
lost without a message. The doc of `compute/obstacle.rs` calls a silent loss of a clamp a defect.

### C-5 (`c5.py`), a drill with T1 and a pocket with T2

| Post | Preamble | First tool | Change to T2 |
|---|---|---|---|
| `linuxcnc` | has `G49` | no `T` word | `M6 T2`, then `M3` |
| `mach3` | no `G49` | no `T` word | `M6 T2`, then `M3` |
| `grbl` | has `G49` | comment | `(TOOL CHANGE: 4 mm flat [T2])`, `M0` |
| `grblhal` | has `G49` | `M6 T1` | `M6 T2`, the board sets the length |

No `G43` is in a program or in `crates/`. `planning/post_reference_notes.md` line 34 gives length compensation "on by
default" for the two reference posts. No ruling about it exists in `planning/`. The rule of the controllers
(no offset without `G43`) is not in a source in this repository [I].

### C-9 (`c9.py`)

A pocket opens the stock at (20,19). A drill with holes at (20,19) and (45,19) follows.

| Drill floor | Stock source | Drilled |
|---|---|---|
| stock bottom, 0.5 below, 6.0 below | remaining | (45,19) only |
| 6.0 below | `fresh` | both, to Z-23 |

The log has the count at INFO level. `summary.json` says "1 of 1 holes". The doc of the function states that such a hole
"has nothing to cut and is dropped" [C]. A user who wants the hole in the board has a stated way: `fresh`.

### C-7 (`c7.py`), a pocket in an ellipse of 44 x 24, 4 mm tool

| `arc_tolerance` | none | 0.05 | 0.5 | 5 | 100 |
|---|---|---|---|---|---|
| cut past the outline (mm) | 0.001 | 0.042 | 0.412 | 0.251 | 0.969 |

The value is never above the tolerance. The size at 5 and 100 depends on the shape, so the 6.1 of the finder is possible.
The CLI accepts all values and gives no message about them.

### C-4 (`c4.py`)

`retract_z = 500` gives `G0 X13.000 Y9.000 Z500.000` before and after the hole. The finder says that the other fields have a
range. That is on purpose: `frame_dependent_fields_carry_no_static_range` (`compute/catalog/tests.rs`) names Drill and
AlignmentPinDrill `retract_z`, and says that a static range refuses valid values. The machine profile has no Z travel, so
no true limit exists to compare with.
