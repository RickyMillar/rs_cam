# Design, row 3k: a helix entry stops when a turn goes no deeper (2026-12-24)

Marks: [C] read in the code, [M] measured, [I] inferred. The code is HEAD `7485218bb`; no code of this design ran.
Work folder: `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/onepass5` (`hx.py`, `rp2.py`, programs in `hx/`).

## Result

- The cause is one loop with one exit: `emit_helix` in `crates/rs_cam_core/src/dressup/entry_descent.rs`, lines 1234 to 1256.
- The repair is one more exit from that loop. Nothing else changes.
- It saves 147 s on rivmap100 and 62 s on the back rough at 3.4 mm (96 s at 4.125 mm), on the machine clock. The front rough keeps its time.
- The shortened programs leave the same final stock and have no contact [M].
- A ramp entry does not have this fault.

## 1. The cause

1. Each step sets `z = max(z - pitch/36, end.z, floor)`. The floor is `EntrySurfaceProbe::floor_z`: the drop-cutter height of the MODEL plus the stock to leave [C].
2. The loop stops only at `z <= end.z` (line 1253) [C].
3. Where the model stands above `end.z` on one side of the turn circle, the floor lifts the tool in each turn. Then `z` never reaches `end.z` [C].
4. So the loop runs to its bound, `max_steps` (line 1226): four times the planned steps plus two turns [C]. The bound was made for this case, but it is far too long.
5. After the loop, the inward spiral takes the tool from the held height to `end` [C].

First example, `rivmap100_live_0925.nc` lines 1432 to 1449: entry at (8.75, 9.00), helix top Z -1.500, target Z -2.450, pitch 2 mm. The depth is 0.95 mm, so the plan has 18 steps. The bound is 18 x 4 + 72 = 144 steps, that is 4 turns. The surface holds each turn between Z -1.500 and Z -2.222.

## 2. The repair

In the loop, after `turns.push(..)` and the test of `end.z`:

- Stop when `k > STEPS_PER_REV` and the new Z is not lower than the Z of the point 36 steps before. Use the slack that the function uses already, `1e-9`.
- Keep `max_steps` as a bound only.
- Keep the spiral, the floor lap and the return to the centre as they are.

**Why this is exact.** The next Z depends only on the present Z and the angle, and a higher Z never gives a lower next Z. If a point is not lower than the point one turn before, then no later point is lower than the point one turn before it. The tool has cut that turn already. So the turns that go away cut nothing.

**The end of the entry does not change.** The spiral still goes to `end`, with the same floor reads and the same slope limit. With `helix_floor_lap` the lap at the target Z still follows.

**The planner follows.** Geodesic Adaptive stamps the emitted entry (`path::emit_bore_helix`, called from `clearing.rs:958` and `:1234`; `path.rs:2646`) [C]. Contour Parallel stamps only the entry disc [C]. So the planner stock never goes ahead of the shorter helix.

## 3. The wood that a shorter helix could leave

- The turns leave none (section 2).
- **The spiral can differ.** It starts at another angle and another height than today. Its wood lies inside the helix radius plus the tool radius. The difference between two spirals is at most half a pitch per turn. With `helix_floor_lap` the lap removes it. Without the lap (Contour Parallel) a small step can stay for the level cut.
- On a smooth slope the loop stops near the low point of the turn. On a vertical wall it stops at the top of the wall lift, so the spiral can be up to two turns longer (one pitch at half a pitch per turn).
- Measured on rivmap100, back rough 4.125 and 3.4, with the whole repeated turns removed from the program: 0 mm3 more and 0 mm3 less wood [M]. This test keeps the old start of the spiral. So the implementer must replay the new programs.

## 4. Seconds

`hx.py` removes whole repeated turns. `cli_3g nc-time` gives the machine clock.

| Program | Helix entries, with repeats | Repeated turns | Seconds at the stated feed | Machine clock, before to after |
|---|---|---|---|---|
| rivmap100 | 83, 64 | 408 | 131.6 | 1955 to 1808 s (**-147**) |
| back rough, 3.4 mm | 17, 10 | 87 | 52.0 | 2458 to 2396 s (**-62**) |
| back rough, 4.125 mm (short copy) | 15, 8 | 126 | 71.4 | 2333 to 2237 s (**-96**) |
| front rough (ramp entry) | 0 | 0 | 0 | no change |

- The lead has 127 s for rivmap100, I have 131.6 s: my script also counts entries that follow a stay-down link.
- Worst entries: rivmap100 at (61.50, 26.75), 14.5 of 19.0 turns, 4.6 s. Back rough 3.4 at (119.00, 344.55), 19.8 of 21.0 turns, 12.1 s.
- Clip jobs, `m4`, 2D and pocket jobs: 0 to 0.3 s.
- Contacts of the cutter, flute top, shank and holder in rivmap100, rapid and fed: 0 before and after [M].

## 5. Ramp entries: not the same fault

- `emit_ramp` makes a fixed number of legs from the depth and the angle. It has no four-times bound [C].
- The surface can hold the far part of a leg, and then two legs can have the same Z there. But the plan still goes down at the start column with each lap [C].
- 0 repeated moves in the front rough, in the back rough with a ramp entry (4.125 and 3.3), and in the ramp entries of the clip jobs [M].
- `ang7.nc` has 4708 repeated moves. It uses the helix entry (`entry_style = "helix"`), so it is this fault.

## 6. The test

**Red case.** New test in `src/dressup/tests.rs`, on the fixture of `an_entry_chord_over_a_model_wall_holds_the_leave_p40` (line 3344): floor at Z 0, wall at X 10 with its top at Z 12, 6 mm flat tool, entry at (5, 0), radius 2.5, pitch 3, end Z 2, helix top 12.5.

1. Take the `EntryHelix` points of the turn phase in groups of 36.
2. Fail when a point and all the 35 points before it have the same Z as one turn before them (`1e-9`).
3. Assert also that the last point is `end`, and that no step is steeper than the helix.

Today the depth is 10.5 mm: 126 steps, a bound of 576 steps, 16 turns [I, calculated]. So it must be red. Injection: remove the new exit.

**Control.** A helix over flat ground keeps each point.

**Tests that hold the shape** (run all):
- `src/dressup/tests.rs`: `test_helix_entry_*`, `helix_and_ramp_descend_at_the_ramp_feed_when_set`, `helix_and_ramp_start_at_the_entry_clearance`, the core slope test near line 2356, `a_helix_with_no_room_for_the_core_ramps_and_names_it_g_simcore`, `an_entry_chord_over_a_model_wall_holds_the_leave_p40`.
- `--test`: `one_entry_rule_two_emitters_p29_8`, `entry_moves_stock_aware_g_rampterrain`, `adaptive3d_entry_stock_aware`, `a_geodesic_layer_opens_with_a_helix_bore_p22b`, `a_non_centre_cutting_tool_never_plunges_into_stock_g_centrecut`, `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`, `an_air_lead_is_an_approach_not_a_plunge_k4`, `adaptive3d_planner_never_ahead_of_emitted_path`.
- Golden `adaptive3d/by_area_helix_cp` in `op_golden_g_opgolden.toml` can move, and `the_volumetric_wrapper_keeps_its_produced_w6_5` reads the same row. A moved value is a proposal to the lead.

## 7. Proof for the implementer

1. The red test, its injection and the control.
2. The four programs of section 4: machine clock, final stock on a 0.05 mm grid, and contacts of the cutter, shank and nut, before and after.
3. `hx.py` gives 0 whole repeated turns.

**Stop rule:** a program that leaves more wood than before, or gets a contact.

## 8. Open points

- `floor_lap_points` has no floor read of its own. Only the chord lift (`hold_entry_chords`) keeps the lap off the model. That lift is on when the op has a gouge probe. I did not check if an op can come without one. It is not part of this row.
