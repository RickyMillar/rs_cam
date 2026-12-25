# Row 3k: a helix entry stops when a turn goes no deeper (2026-12-25)

Base: HEAD `2f5021b00` (code of `b34751fd5`). Design: `design_3k_helix_repeat.md`. Nothing is committed.
Work folder: `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/lead/cut/onepass5/b3k` (logs, CLIs, programs, scripts).

## Result

- `emit_helix` has one more exit. The equal turns go away.
- No program is slower. rivmap100 saves 173 s, the back rough saves 64 s (3.4 mm) and 95 s (4.125 mm).
- The final stock is the same, except 0.037 mm3 in rivmap100 (section 4). No contact.
- **The code differs from the accepted design in one point** (section 2). The lead must accept that point.
- One golden row moves. I did not bless it (section 6).

## 1. What I built

- `crates/rs_cam_core/src/dressup/entry_descent.rs`, `emit_helix`: the loop stops when the new Z is not lower than the Z of 36 steps before (slack `1e-9`), at a step that is a whole number of turns before the bound `max_steps`. `max_steps` stays as a bound.
- `crates/rs_cam_core/src/dressup/tests.rs`: the sentry `a_helix_turn_that_goes_no_deeper_is_the_last_3k`.
- No advisor tool is available in this session, so I made no advisor call.

## 2. Where the code differs from the design

The design stops at the FIRST equal step. I built that form first, and it fired the stop rule.

- The spiral after the loop then starts at another angle. Geodesic Adaptive stamps the emitted spiral, so its next cuts turn differently. In rivmap100, 2300 fed moves went away and 1619 moves were new.
- The wood that stands moved in both directions (table).
- So I used the one fix attempt: only WHOLE turns go away. The loop stops at the angle where the bound stops it today. The spiral, its height and the stock for the planner stay the same to the last bit.
- The cost is less than one more turn for each held entry.

| Program | First equal step (design): time, wood more / less | Whole turns (built): time, wood more / less |
|---|---|---|
| rivmap100 | -185 s, 9.270 / 10.684 mm3 | **-173 s**, 0.037 / 0 mm3 |
| back rough 3.4 | -65 s, 7.725 / 5.203 mm3 | **-64 s**, 0.000 / 0.000 mm3 |
| back rough 4.125 | -99 s, 24.857 / 25.474 mm3 | **-95 s**, 0 / 0 mm3 |

The largest single place of the first form was 1.6 mm higher than before. I did not check if that wood was over the model limit.

## 3. The sentry

Fixture: floor Z 0, wall with its top at Z 12, 6 mm flat tool, radius 2.5, pitch 3, Z 12.5 to Z 2. The judge is the step rule, run for 40 turns.

| Arm | HEAD | Now |
|---|---|---|
| The hold is at the start of the turn | red: 508 of 576 steps repeat | green |
| The hold is later in the turn (mirrored wall) | red: 526 of 576 steps repeat | green; the lowest Z at each of the 36 angles is the lowest that the model permits |
| The target is reached after a hold (wall top Z 3) | green | green, each step bit-equal |
| No hold, flat ground | green | green, each step bit-equal |

The sentry also holds: the last point is the target; no step of the turns or of the spiral is steeper than the helix; the spiral starts at the angle and the height of today.

| Injection | Result |
|---|---|
| a: the emitter of HEAD | red, the text above |
| b: stop at the first held step | red: "at step 0 of the turn the helix stays at 12.417, the model permits 12.000" |
| c: stop at the first equal step (the design form) | red: "the angle" |

## 4. The programs

All programs come from the profile `release-fast`: `cli_15` before, `cli_f` after. Timer: `cli_15 nc-time`.

| Program | Before | After | Change |
|---|---|---|---|
| rivmap100, the 3D Rough | 773 s | 600 s | -173 s |
| rivmap100, whole | 1955 s | 1782 s | -173 s |
| back rough 3.4, the rough | 2005 s | 1941 s | -64 s |
| back rough 4.125, the rough | 1879 s | 1784 s | -95 s |
| front rough | 1562 s | 1562 s | 0 s, byte-equal program |
| 22 gate programs | 16276 s | 16008 s | 20 programs byte-equal; rivmap100 -173 s, `base` -95 s |

The earlier forecast was -147, -62 and -96 s, from edited programs. rivmap100 saves 26 s more than the forecast. I did not trace that difference.

**The end of the entry** (`ends.py`, each entry that ends at its centre: 17 + 15 + 74; `hx.py` counts 83 in rivmap100, so 9 entries there are not in this check):
- The place, the lowest Z, the last Z and the last straight fall are equal in each entry.
- The flat turn stays in all entries that have one: 9 of 9 (3.4 mm) and 7 of 7 (4.125 mm). rivmap100 has none, before and after.
- Each difference between the programs lies inside a helix entry (12, 8 and 70 places).
- The scan `hx.py` finds at most 1.0 repeated turn in an entry (before: up to 30.2 turns).

**Contacts** (exact swept replay, cutter, flute top, shank and nut, rapid and fed moves): 0 in each program, before and after.

**The 0.037 mm3 in rivmap100:** 4 arcs of the entries are fitted differently. Each cell with more wood is at most 0.012 mm higher than a base cell within 0.05 mm, so the hole wall moves sideways by less than one 0.05 mm cell. 8 cells are more than 0.05 mm higher, all at a wall.

**Wide rows:** `a_rough_takes_one_pass_per_layer` is green with its expected values as they are. No row changed.

## 5. Gates

| Gate | Result |
|---|---|
| core `--lib` (test-support) | 3045 passed, 8 failed, 15 ignored: the 8 known names of `reds.json` |
| `--lib dressup::` after the last edit of the sentry | 172 passed, 0 failed |
| 47 integration tests (the design list, both folder lists, more roughing tests) | red only in 7 known files, see below |
| viz `--lib` | 778 passed, 0 failed, 3 ignored |
| mcp | 43 passed, 0 failed |
| cli | all targets passed, 0 failed |
| clippy, workspace, three features, `-D warnings` | clean |
| `cargo fmt --all -- --check` | clean |

I ran the 7 red files, and 7 of the 8 red lib rows, on the emitter of HEAD too. The text of each failure is equal, except the golden row in section 6. The 7 files:
`adaptive3d_emission_byte_parity` (5 red), `every_op_keeps_its_toolpath_g_opgolden` (1), `a_rest_entry_does_not_peck_through_cleared_air_d55` (1), `a_clearing_cut_holds_the_pass_load_g_adaptpassload` (1), `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels` (1), `adaptive_plans_every_inset_piece_g_adaptpieces` (1), `every_wide_step_has_a_named_source_p22a` (1).
The eighth lib row is `the_envelope_meets_its_time_budget`. It is a wall-clock test (1104 ms), so I did not compare it.

After these runs I changed one line of the sentry (a cast that clippy refuses). The emitter did not change.

## 6. A moved golden value: a proposal, not blessed

`op_golden_g_opgolden.toml`, row `adaptive3d/by_area_helix_cp`. The row is red on HEAD too.

| Field | Golden | HEAD | Now |
|---|---|---|---|
| `cutting_length_mm` | 2370.265 | 2638.811 | 2257.113 |
| `move_count` | 646 | 646 | 480 |
| `arc_count` | 254 | 254 | 102 |
| `linear_count` | 386 | 386 | 372 |
| `span_count` | 323 | 323 | 171 |
| `gcode_hash` | `8ac7f113a2380a77` | equal | `1da3f9214a723d59` |
| `moves_hash` | `b6bcd4de0002eb66` | equal | `b1fba1313097bdad` |
| `spans_hash` | `7ecb60a34e34c22f` | equal | `e7e12cc75aafd901` |

Reason: the helix entries of this case lose their equal turns (381.7 mm of cutting length).

## 7. Breaks

A program with a held helix entry has fewer moves. No API and no file format changes.

## 8. Open points

1. **The start angle of the spiral is arbitrary.** It comes from the old bound (four times the steps plus two turns). A better angle can save up to one more turn for each entry (12 s in rivmap100), but it moves the plan. That is a separate change.
2. **A last straight fall is possible (old, not changed).** In the wall fixture the spiral ends 2.341 mm (or 2.569 mm) above the target, and the last move falls straight at the centre. HEAD does the same. In the three real programs the largest such fall is 0.002 mm.
