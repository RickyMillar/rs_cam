# Findings C: drill, bore, alignment_pin_drill, project_curve, export

Status: complete (agent `cut-search-c`, 2026-12-23). The most important rows are C-1, C-2, C-3, C-5 and C-8.

Marks: [C] read in the code, [M] measured from emitted G-code, [I] inferred.
`CLI` and `W` are the paths of the brief. The job generator is `W/lib.py`; the jobs are in `W/fx`, the output is in `W/out`.
Command form: `timeout 120 CLI --memory-limit 3GiB project W/fx/JOB.toml --emit-gcode W/out/JOB.nc --output-dir W/out/JOB --feed-modulation off`.

| ID | Operation | What happens | Size (mm) | Severity | How sure |
|---|---|---|---|---|---|
| C-1 | export, every operation | Z datum `table` on a top setup with `origin_z` not 0: program Z0 is the world Z0, but the file header says "zero Z there" for the table | the full `origin_z` (24 in the test) too low | part, tool | high for the numbers; the GUI header text is read in the code, not run |
| C-2 | export, every operation | XY datum "Center of Stock" (or a corner that is not front-left): program X0 Y0 stays at the front-left corner, but the run book says "Zero XY: Center of Stock" | half the stock (35 and 25 in the test) | part | high |
| C-3 | alignment_pin_drill in a turned setup | The pin drill does not turn the pin positions with the setup: the holes are at the unturned places, and a hole that falls outside the turned stock is left out with no message | 39 to 59 at 180 deg, 1 of 3 holes missing at 90 deg | part | high |
| C-4 | drill, alignment_pin_drill | `retract_z` has no upper limit: with 500 the tool goes to Z500 after each hole, with no warning | 500 up | tool (limit switch or alarm) | high for the motion; low importance |
| C-5 | export `linuxcnc` and `mach3`, a program with two or more tools | The tool change is `M5`, `M6 T5` with no `G43`, and LinuxCNC gets `G49` in the preamble: tool 2 runs with the length of tool 1. The first tool has no `T` word at all | the difference of the two tool lengths (often 10 or more) | part, tool | high for the G-code; medium for the controller (its rule is known, not tested) |
| C-6 | drill, bore and project_curve near or under a clamp | A drill hole that the clearance zone of a clamp covers is not drilled, and a bore is cut as a half hole; no output of the product says so | the full hole (15 mm deep in the test) | part (missing hole) | high |
| C-7 | arc fitting (dressup), seen on pocket | `arc_tolerance` has no upper limit in a project file: the arcs leave the path by about the stated value, and the cutter goes past the outline with no warning | 2.2 at 5.0; 6.1 at 100; 0.4 at 0.5 | part | high for the numbers; low importance (the GUI limits the field to 0.01 to 0.5) |
| C-8 | every operation with `stock_source = from_remaining_stock` that goes below the stock at a place outside the stock; seen on profile, pocket, drill, pin drill | The air-cut filter reads the place outside the stock as air at every depth, and changes the fed entry to a G0 that goes down into the spoilboard | 3.0 in the main test; 0.5 for a 0.5 mm through cut; 6.5 for a drill | tool | high for the motion; it needs a board at that place |
| C-9 | drill with `from_remaining_stock` over an existing opening | A hole with no stock above its bottom is left out, also when its floor is below the stock; no report names the hole | the full hole in the board (12 deep in the test) | part (missing hole) | high for the motion; medium that it is an error |

## C-1: the table datum does not put Z0 on the table

Jobs [M]: `two_table.toml`. Stock 70 x 50 x 24, `origin_z = -24`, setup S0 `top`, setup S1 `bottom`, both `z_datum = "table"`.
The drill depth is 10 below the top. The tip must be at 24 - 10 = 14 above the table in both setups.

G-code [M]:

- S0: `G0 X10.000 Y8.000 Z5.000`, then `G1 X10.000 Y8.000 Z-10.000 F300`. Z0 is the stock TOP.
- S1, same file, same `G54`: `G0 X10.000 Y42.000 Z29.000`, then `G1 X10.000 Y42.000 Z14.000 F300`. Z0 is the table.

The operator zeroes on the table, as the datum says. Then the S0 plunge goes to 10 mm below the table (24 mm too low).
The rapid to Z5.000 goes 19 mm into the stock at G0.

Cause [C]: `SetupEvalContext::export_datum_shift` (`crates/rs_cam_core/src/session/eval_context.rs`) returns `dz = 0` for
`MachineTable`. A top setup with no turn emits in the world frame, so Z0 is the world Z0. All other setups emit in a frame with
the stock bottom at 0. The two agree only when `origin_z = 0`.
`origin_z` is not 0 in a usual 2D job: `StockConfig::update_from_bbox` sets `origin_z = bbox.min.z - z` for a flat drawing.

What the product says:

- The program has no line about Z0, and no export warning [M].
- The per-setup file header of the GUI and MCP says `Z0 = machine table / spoilboard -- zero Z there (NOT applied to coordinates)`
  (`setup_file_header`, `crates/rs_cam_viz/src/io/export.rs`) [C]. For a second file it says `Z0 stays on the spoilboard, do not re-zero Z`.
- The run book says `Z datum: Machine Table. Z0 is the stock top.` [M]. The last part is correct and disagrees with the first part.

Best argument against: the doc comment of `export_datum_shift` states that the table datum is not applied, and the header has the
words "NOT applied to coordinates". But the same header line tells the operator to zero on the table. The run book page is correct
when the operator reads the second sentence. The rivmap and wanaka jobs have `origin_z = 0`, so they are correct.

## C-2: the XY datum is a label only, and the run book prints it as the zero

Job [M]: `tab_stock_top.toml`. Stock 70 x 50, `xy_datum = "center"`, a hole at 10, 8 from the front-left corner.
With the zero at the centre the hole must be at X-25 Y-17.
G-code [M]: `G1 X10.000 Y8.000 Z-10.000 F300`. X0 Y0 is the front-left corner.
Run book [M] (`W/out/tab_stock_top.runbook.html`), first step: `Stock on the bed, Top up, clamps on. Zero XY: Center of Stock.`

The operator who does this step cuts the whole job 35 mm in X and 25 mm in Y from its place.

Cause [C]: `export_datum_shift` reads only `z_datum`. The run book prints `setup.datum.xy_method.label()`
(`export/runbook/mod.rs`, `export/runbook/html.rs`). The setup view of the web UI also draws the zero mark at the selected place
(`crates/rs_cam_viz/src/web/setup.rs`, the match on `xy_method`).
What the product says: no warning. The per-setup header of the GUI and MCP says `DATUM: X0 Y0 = stock min corner` [C]; the CLI file
and the split files of the run book do not have this line [M].

Best argument against: the GUI file header states the correct corner, and the run book picture draws the zero at the corner.
The words of the step still name a different point.

## C-3: the pin drill ignores the turn of the setup

Jobs [M]: `pinvs90.toml` and `pinvs180.toml` (generator `W/t7.py`). Stock 70 x 50 x 24, origin 0, `face_up = "top"`, three stock pins at
(10, 9), (60, 25), (30, 44). The setup has two operations: a pin drill, and a `drill` on a drawing with circles at the same three places.

G-code [M], the XY of the `G1` lines in the setup turned 180 degrees (map: `(70 - x, 50 - y)`):

| Hole | By hand | `drill` | `alignment_pin_drill` | Error |
|---|---|---|---|---|
| 10, 9 | 60, 41 | X60.000 Y41.000 | X10.000 Y9.000 | 59.4 |
| 60, 25 | 10, 25 | X10.000 Y25.000 | X60.000 Y25.000 | 50.0 |
| 30, 44 | 40, 6 | X40.000 Y6.000 | X30.000 Y44.000 | 39.3 |

In the setup turned 90 degrees (map: `(50 - y, x)`) the `drill` is correct: (41, 10), (25, 60), (6, 30). The pin drill makes only two holes,
(10, 9) and (30, 44). The hole at X60 is outside the turned stock, which is 50 wide, and it is absent from the program.

Hand calculation of the effect: the pin holes are then at `(70 - x, 50 - y)` of the board. A `bottom` setup at 0 degrees expects them at the
stock pins. The board does not go on the dowels in the planned position, or it goes on them half a turn away from it.

Cause [C]: `pin_holes_in_emission_frame` (`crates/rs_cam_core/src/compute/execute/drilling.rs`) adds only `stock_bbox.min` to the pins. Its
comment says that this is "a provable no-op for a non-identity one". The translation is a no-op, but the turn and the flip are absent.
`PinSetupMap` (`compute/alignment_pins/mod.rs`) states the correct rule: "The map is the setup transform ... because pins are stock-local".
The sentry `pindrill_emission_frame_g_pindrill.rs` tests only the translation (`a_flipped_setup_pin_translation_is_a_no_op`).

What the product says [M]: for a `top` setup with a turn, nothing about the position or about the missing hole. It says the opposite: "TP2
'holes_same_xy' drills 3 hole(s) at the stock pins, and the pin-drill operation drills the same holes."
For a `bottom` setup the pin positions are also not mapped. There the product warns ("Alignment pins do not survive the flip", or "are not
judged" for a quarter turn). A pin set that is symmetric about the flip axis maps onto itself, so a usual `bottom` setup is correct.

Best argument against: the usual job drills the pins in a `top` setup with no turn, and that case is correct (tested with two stock origins).

## C-4: `retract_z` accepts a height that no machine has

Job [M]: `p_rz_big.toml`, the `drill` job with `retract_z = 500`. G-code after each hole: `G0 X10.000 Y8.000 Z500.000`, last move `G0 Z500.000`.
The other drill fields refuse a value outside a stated range (`peck_depth` 0.5 to 50, `retract_amount` 0.1 to 5, `feed_rate` 1 to 5000).
No warning is in the log or in the program. `rg` finds no Z travel in the machine profile, so no check can report it [C].
Best argument against: the user typed the value, the move goes away from the work, and a machine with soft limits stops with an alarm.

## C-5: LinuxCNC and Mach3 change the tool with no length offset and no stop to zero again

Jobs [M]: `post_linuxcnc.toml`, `post_mach3.toml` (generator `W/t8.py`): a drill with T4, a bore with T5, then a flip and T4 again.

G-code of `post_linuxcnc.nc` [M]:

```
G17 G21 G90 G91.1 G40 G49 G80
G54
M3 S6000                      <- T4 is not named; only the comment (LOAD: ... [T4])
...
G0 Z12.0000
M5
M6 T5
M3 S16000
G0 Z12.0000
G0 X25.0000 Y30.0000 Z12.0000
```

`mach3` has the same lines, without `G49`. There is no `G43`, no `H` word, no `M0` and no message that asks for a new zero.
The other two posts are correct here. `grbl` writes the tool name and `M0`, so the operator can zero again. `grblhal` writes `M6`, and the
`$341` tool change of the controller sets the length offset (header of `posts/grblhal.toml`) [C].

Hand calculation: with T4 set to zero on the stock top and T5 10 mm longer, `Z-8.000` puts the tip of T5 at 18 mm below the top.
With T5 10 mm shorter, the bore does not touch the wood.

Cause [C]: `tool_change` in `crates/rs_cam_core/posts/linuxcnc.toml` and `mach3.toml` has only `M5` and `M6 T{tool_number}`.
`rg G43 crates/rs_cam_core` finds nothing. `planning/post_reference_notes.md` line 34 says for `G43`/`H`: off for Grbl, "on by default" for LinuxCNC and for Mach3.

What the product says [M]: no warning in the log, in the program or in the run book.
Best argument against: a LinuxCNC machine can remap `M6` to a macro that measures the tool and sets the offset, and a Mach3 `M6` macro can do
the same. The post does not state that it needs such a macro. The operator of this repository uses `grblhal`, which is correct.

## C-6: a hole near a clamp is left out with no message

Repeat [M]: `cd W && uv run --offline --with numpy python t10.py`. It writes and runs `fx/clamp_cross.toml` and
`fx/clamp_under.toml`. The stock is 70 x 50 x 24, the tool is the 6 mm drill, and both clamps of the fixture are on.

| Job | Holes in the drawing | Holes in the program |
|---|---|---|
| `clamp_cross` | (3,10) (3,47) (66,47) (66,10) | (3,10) (66,10) |
| `clamp_under` | (10,10) (3,32) | (10,10) |

G-code of the missing hole in `out/clamp_under.nc`, complete:

```
G0 X3.000 Y32.000 Z12.500
G0 X3.000 Y32.000 Z12.500
G0 X3.000 Y32.000 Z12.500
G0 X3.000 Y32.000 Z12.500
M5
```

Hand calculation for (3,47): the clamp ends at Y 42.5. Clearance 2 and tool radius 3 give a zone to Y 47.5. The hole
centre at Y 47 is 0.5 mm inside the zone. The hole edge (Y 44) is 1.5 mm from the clamp body, so an operator can
expect this hole.

- The motion itself is safe: the tool does not touch the clamp. The defect is the missing report.
- Cause [C]: `clip_annotated_to_obstacles` (`compute/obstacle.rs`) splits each move and returns only the clipped path
  and its re-entries. It returns no count of removed cuts. No diagnostic id for a cut that an obstacle removed exists in
  `diagnostics/ids.rs` (only `project.obstacle_collision`). The drill keeps the holes in its list, so no "hole left
  out" note comes from the drill either.
- What the product says [M]: the log, the G-code comments and the files in the output directory have no line about the
  lost holes. The plan says `blocked=0 failed=0`. The only warning (`tool.v_tip_unmodelled`) has a different subject.
- Against: `FEATURE_CATALOG.md` states that every operation keeps the tool out of each obstacle, so the operator can
  predict the result. The viewport also draws the clearance ring. But a Bore and a Drill give a note when they leave out
  a hole for its size, so silence here is not the rule of the product.
- The summary file makes it worse [M]: `out/clamp_under/summary.json` has the limit row "drill peck depth (within) ...
  2 of 2 holes". The program drills one hole.
- A Bore beside a clamp gives a half hole [M]. `t13.py`, case `clamp`: a circle of diameter 8 at (10,32), clamp X min on.
  The program cuts only the side X >= 10.020 (`out/b_clamp.nc`) and skips the side X < 10 at each helix turn, down to
  Z-8. The hole is a D shape. The two circles away from the clamp are correct. No output says that a hole is incomplete.
  For a circle of the wrong size the same operation gives the verdict "Some selected items are not cut" (case `big`), so
  the report exists and only the clamp case does not use it.
- A `project_curve` beside a clamp has the same defect [M]. `t18.py`, case `clamp`: a line from X1 to X35 at Y32 is cut only
  from X8.607. 7.6 mm of the line is not cut, and no output says so.

## C-7: a large arc tolerance cuts past the outline

Repeat [M]: `cd W && uv run --offline --with numpy --with shapely python t24.py`. One pocket, 3 mm flat tool, `arc_fitting = true`.
The script expands each G2/G3 and measures how far the cutter edge goes past the drawn outline.

| `arc_tolerance` | Overcut (mm) | Place |
|---|---|---|
| no arcs | 0.008 | |
| 0.05 | 0.022 | |
| 0.5 | 0.417 | |
| 5.0 | 2.233 | X13.03 Y25.61 |
| 100.0 | 6.062 | X37.27 Y5.44 |

The values 0.0 and -1.0 make no arcs, and no message says so.

- Cause: the only limit is the range of the GUI field, 0.01 to 0.5 (`crates/rs_cam_viz/src/ui/properties/linking_dressup.rs`) [C].
  The `CLI project` run accepts all the values above [M].
- What the product says [M]: exit code 0. The one export warning is `project.sim_outside_envelope`, which has a different subject.
- Against: the arcs keep the stated tolerance, so the program does what the file asks. The GUI cannot make a value above 0.5.
  At 0.05 the error is 0.02 mm.

## C-8: a rapid down into the spoilboard beside the stock

Repeat [M]: `cd W && uv run --offline --with numpy --with shapely python t35.py`. Stock 70 x 50 x 24, Z0 on the stock top, so the
stock bottom and the board top are at Z-24. Profile `outside`, 6 mm flat tool, rectangle (30,10) to (78,40), floor
`stock_bottom` + 3.0, `depth_per_pass` 3.0. The right side of the rectangle is 8 mm outside the stock.

G-code [M], `out/a_c8_from_.nc`:

```
455: G1 X78.000 Y43.000 Z-27.000
456: G0 X78.000 Y43.000 Z5.500
457: G0 X78.000 Y7.000 Z5.500
458: G0 X78.000 Y7.000 Z-27.000
459: G1 X30.000 Y7.000 Z-27.000 F1000
```

Hand calculation: the pass before this one is at Z-24.000, the board top. Line 458 is the first move below Z-24 at X78 Y7.
The end mill thus goes -24 - (-27) = 3.0 mm straight down into the board at the rapid rate.
The same job with `stock_source = "fresh"` has no G0 below Z-24; the tool gets there with G1.

Other cases [M]:

| Job | Rapids that go down below Z-24 | Script |
|---|---|---|
| profile, floor + 0.5 | to Z-24.5 | `t33.py` |
| profile, floor + 8, `ramp`, `helix` and `none` entry | to Z-26.182, -29.091, -32.000 | `t33.py` |
| pocket (30,-15) to (90,40), floor + 3 | 4 rapids to Z-27, for example line 981 `G0 X33.000 Y-12.000 Z-27.000` | `t32.py` |
| drill at X-10 Y20, peck 6, floor + 12 | `G0` to Z-24.500, then `G0` to Z-30.500; no fed peck is left | `t30.py` |
| pin drill at (-20,80) | `G0` to Z-24.500 and no fed move | `t26.py` |

Cause [C]: `is_in_air` in `crates/rs_cam_core/src/dressup/air_cut.rs` says "Empty ray or off-grid = definitely air".
`filter_air_cuts` (`dressup/mod.rs`) then writes a run of air moves as G0 up, across and down to the resume point.
Neither has the height of the stock bottom as a limit. Material below the stock is outside the model of the filter.
The filter runs only for `from_remaining_stock`.

What the product says:

- Profile [M]: `summary.json` has "Cuts below the stock" for the operation, with both stock sources. It does not name a rapid.
  The log has no warning line for the `from_remaining_stock` job. `rapid_collision_count` cannot see it: the simulation has no board [I].
- Drill at X-10 [M]: no message. Pin drill [M]: "alignment pin(s) are not wholly inside the stock".

Attempts to disprove:

- A through opening on the grid: a drill of equal size in it, and a pin drill over it, stay fed below the stock [M]. The tests
  show the rapid only outside the stock.
- I found no ruling about the board in `planning/` or in `dressup/`. `findings_A.md` and `findings_B.md` do not have this case.
- With the floor at the stock bottom, there is no such rapid.

Best argument against: beside the stock there can be no board, and then the move is in air. The product has no board in its model.
But a through cut with a floor below the stock has a meaning only when a board is there, and the `fresh` job feeds at the same place.

## C-9: a hole over an opening is left out, and only the log says so

Repeat [M]: `cd W && uv run --offline --with numpy --with shapely python t29.py`, cases A and A2. A pocket cuts a through opening of radius 8 at (20,20).
A drill then has the floor `stock_bottom` + 12. One of its holes is at (20,20), in the opening.

- `out/h3.nc`: the program has the other hole down to Z-36.000 and no motion at (20,20).
- `out/h3b.nc` (only the hole in the opening): the drill has no cutting move.

Cause [C]: `compute/execute/drilling.rs` drops a hole when the column has no stock above the bottom of the hole. It writes
`drill: dropped holes with no remaining stock above their bottom` at the INFO level only.

What the product says [M]:

- `h3`: the INFO line gives the count of dropped holes and no position. No warning. `summary.json` says "1 of 1 holes" for a drawing with two.
- `h3b`: the console says `'drill2': no cutting move · as stated`. `summary.json` says "0 of 0 holes".

Best argument against: the rule is correct when the floor is at the stock bottom, because there is nothing to cut. A hole in
the board below an opening is a rare wish. The missing report is the same class as C-6.

## Smaller remarks, not findings

- Mach3 has the spin-up dwell only in the preamble, not after a tool change [M]. The unit of `G4 P` in Mach3 depends on its setting [I].

## Cases tried that are correct

All rows are [M].

- Drill, 48 frame cases (top and bottom, 4 turns, table and stock-top datum, 3 origins): position and depth are correct, except C-1.
- Side faces, 96 cases: a clear refusal and `export.op_left_out`.
- Drill, bad values (`retract_amount` -4, 0, 50; `peck_depth` -3; floor depth -5; `feed_rate` 0, -50, 1e6, NaN; `spindle_rpm` 0): refused with a reason.
- Drill, `chip_break`, peck 4, dwell, `retract_z` -8: correct motion.
- Drill floors `stock_bottom` 0 and 1, `z` -10 and 5, `stock_top` 7: correct Z. Bore floors `stock_bottom` 0 and 1: correct Z.
- Drill, floor depth 80 in a 24 mm stock: only B-7 applies.
- Drill on remaining stock in a pocket of depth 10: the pecks start at the pocket floor.
- Drill that straddles a pocket wall, 8 positions: the R plane stays above the higher side.
- Pin drill, top setup with no turn, two origins: position and depth are correct.
- Pin drill, `spoilboard_penetration` 0, -3, -30, 50, 1000 and `peck_depth` 0: refused.
- Pin drill, a `diameter` that matches no pin: not generated, with a clear message. A tool of the wrong size: a clear warning.
- Four posts, 405 moves each: grbl and grblhal are equal; linuxcnc and mach3 differ by 0.001 mm of rounding. T, S, F and dwell agree, except C-5.
- Tool and setup changes: retract before the change, Z first after it, travel above the clamps. The last move is `G0 Z29.500`.
- Drill with clamps: travel lifts to Z12.500.
- Native drill cycles G81, G82, G83 (grblhal): equal to the written-out form, with G80 at the end.
- Bore, diameters 9 and 10, pitch 1, 3, 10, `finish_allowance` 0.3, 16 frames: radius, Z and feeds are correct. Bad values are refused.
- project_curve, Z on a slope: error below 0.0005 mm. 32 frame cases are correct.
- project_curve, `side` and `lateral_offset` in 8 frames: the correct side and distance.
- project_curve, `depth_per_pass`, `depth`, `point_spacing`, `chain_distance_mm`, feeds out of range: refused.
- project_curve partly off the mesh: cut only over the mesh. `projection = "point"` and `keep_within_flute_length`: correct.
- project_curve `from_below` in a top setup cuts through the stock, but the product warns.
- Arcs with `arc_tolerance` 0.005 to 0.05, four frames, four posts: the path stays in the tolerance; G2 and G3 have the correct direction.
- `segment_merge_tolerance` 0.05 to 50: the largest deviation is 0.0085 mm. `lead_radius` -3, 2, 30 and link distance 100: no overcut.
- A second profile in an open slot with a floor below the stock: no motion, and the product warns.

Not tried: links between open curves with `chain_distance_mm` over a raised surface; a real controller.
