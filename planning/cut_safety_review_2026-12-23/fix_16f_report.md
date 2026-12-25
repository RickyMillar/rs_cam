# Row 16f: a stated helix and a tool that does not cut at its centre (2026-12-26)

Base: HEAD `2f18faa14`. Nothing is committed.
Work folder: `/home/ricky/.cache/rs_cam_lead_scratch_2026-12/lead/cut/onepass5/b16f` (`b/` before, `a/` after, `bc/` and `ac/` the centre-cutting twins, `cli_h`, logs).
A "core tool" is a tool that is stated not to cut at its centre. All cases use the 18 mm bit: core 8 mm, blades 1 mm below it.

## Result

- With a core tool, 2D Adaptive now gives the same program for the styles none, ramp and helix, in all 29 shapes.
- A stated helix now cuts all the wood that the entry none cuts. The four shapes that gave no program now give one.
- The programs of the styles none and ramp are byte-equal to HEAD (58 of 58).
- No gate program, no wanaka program and no program with a centre-cutting tool moves.

**Two points need your decision (section 3):** the core goes into wood in 6 shapes where a stated helix had no contact before, and 5 shapes take 5 to 17 s more for less than 0.4 % more wood.

## 1. What I built

- `planner_helix` (`session/compute.rs`) turns the later plans on for each core tool. Before, it turned them on only when the stated style was not a helix. It stays the one owner of the rule.
- **Break:** the field `PlannerHelix.is_fallback` is now `plans_the_rest`, with a new doc. There is no alias.
- The later plans take the entry that you named: helix where it has room, else the ramp, else the plunge with its warning.
- `adaptive/mod.rs` has a new doc and a new name for one variable. Its logic does not change.
- `adaptive/CLAUDE.md` (2995 characters) and `dressup/CLAUDE.md` (3995 characters) have the rule and the sentry. In `dressup/CLAUDE.md` I made some sentences shorter to stay below 4000. Their meaning is the same.

No advisor tool is available in this session, so I made no advisor call.

## 2. The check before the build: a centre-cutting tool

I compared the helix with the entry none on the 29 shapes. The replay uses the full cutter, with no core.

No shape keeps an uncut narrow part. Three shapes lose more than 2 % of the wood with the helix. I did not repair them, as you ordered.

| Shape | Loss | Wood left | Largest half width of a part |
|---|---|---|---|
| r3 | 3.7 % | 337 mm3 in 60 parts | 0.58 mm |
| r8 | 2.7 % | 280 mm3 | 0.42 mm |
| r10 | 2.1 % | 189 mm3 | 0.80 mm |

This wood is thin slivers at the walls. c30 loses 2.0 %. The other shapes are between 1.6 % less and 1.4 % more, and adapc20 cuts 22 % more with the helix. I did not look for the cause of the slivers.

## 3. The programs: stated helix, core tool

The contacts come from the exact swept replay (core, shank and nut, on rapids and on fed moves). Before the change no shape had a contact. After it there is no shank or nut contact.
"Half width" is that of the widest part that only the new program cuts.

| Shape | Time before | Time after | Wood before, mm3 | Wood after, mm3 | Half width, mm | Core after: moves / depth |
|---|---|---|---|---|---|---|
| strip 24 mm | no program | 47 s | 0 | 12556 | 12.00 | 51 / 5.19 |
| bell | no program | 2 m 19 s | 0 | 25868 | 12.80 | 63 / 10.00, 1 rapid |
| circle 20 mm (adapc20) | no program | 6 s | 0 | 2042 | 2.55 | 1 / 10.00, 1 rapid |
| circle 26 mm (adapc26) | no program | 19 s | 0 | 5223 | 12.65 | 38 / 10.00, 2 rapids |
| two pockets | 19 s | 54 s | 8814 | 12024 | 4.00 | 20 / 10.00, 7 rapids |
| keyhole | 30 s | 94 s | 16964 | 21364 | 10.00 | 5 / 10.00, 2 rapids |
| triangle | 20 s | 59 s | 11609 | 13474 | 3.20 | 0 |
| arm 7 mm | 25 s | 90 s | 15729 | 17206 | 1.36 | 0 |
| arm 12 mm | 30 s | 75 s | 16964 | 17785 | 2.10 | 0 |
| r5 | 19 s | 48 s | 10961 | 12005 | 2.20 | 0 |
| r9 | 32 s | 62 s | 10878 | 11565 | 1.10 | 0 |
| r0 | 19 s | 31 s | 9016 | 9696 | 1.41 | 0 |
| r3 | 18 s | 29 s | 8251 | 8896 | 1.44 | 0 |
| r2 | 19 s | 30 s | 8922 | 9331 | 1.65 | 0 |
| island | 2 m 03 s | 2 m 21 s | 31112 | 31506 | 2.06 | 0 |
| L | 51 s | 75 s | 21800 | 22109 | 0.94 | 0 |
| r4 | 39 s | 45 s | 7962 | 8110 | 0.81 | 0 |
| r6 | 57 s | 62 s | 8697 | 8804 | 0.60 | 0 |
| arm 5 mm | 33 s | 38 s | 16653 | 16700 | 0.28 | 0 |
| arm 3 mm | 32 s | 37 s | 16376 | 16419 | 0.28 | 0 |
| slot and adap (two shapes) | 38 s | 55 s | 34706 | 34756 | 0.28 | 0 |
| adap3 | 32 s | 44 s | 10412 | 10427 | 0.28 | 0 |

c30, r1, r7, r8, r10 and r11 do not change.

**Decision 1: the core contacts.** In the first 6 rows the core now goes into wood, on rapids too in 5 of them. These are the programs of the style none that you accepted in 16b, and each has its plunge or descent warning. But the helix is the default of a new toolpath, so more jobs now get them. Row 16g holds the keyhole. The rapids in the two pockets are the worst case (7 moves).

**Decision 2: the seconds.** The operator accepts more time only for useful cutting. In these 5 shapes the case is weak:
- slot and adap: 17 s more for 50 mm3 (0.1 %).
- adap3: 12 s more for 15 mm3 (0.1 %).
- arm 3 mm and arm 5 mm: 5 s more for 43 and 47 mm3 (0.3 %).

This wood is one sliver of 0.28 mm half width at the wall. The seconds follow from your rule that the three styles give the same program; the styles none and ramp have them since 16b. A limit on the size of the wood that starts a later plan would remove them for all three styles. I did not build it: I have no derived value for that limit.

New warnings: most changed programs now have the line `helix_inside_core`. The 6 shapes with contacts also have the plunge or descent warning.

## 4. Other programs

| Set | Result |
|---|---|
| Centre-cutting tool, 29 shapes with three styles | 87 of 87 byte-equal |
| The older twins with a centre-cutting tool | 112 of 112 byte-equal |
| Other operations with the core tool (Profile, Drill and more) | 55 of 55 byte-equal |
| Gate programs (base `g_3k`, rivmap100 is one) | 22 of 22 byte-equal, 16008 s before and after |
| Wanaka: ring, d34, d4125, front | 4 of 4 byte-equal |

An extra check: keyhole, two pockets, strip and arm 7 mm with the path strategy `ContourSpiral`, the three other cleanup strategies and slot clearing. Helix and none give the same program in all 20 pairs, and each plan ends.

## 5. The sentry

File: `a_core_tool_goes_down_only_beside_its_core_g_coredescent.rs`, 11 tests, green.
- `each_stated_style_leaves_no_arm_uncut` (keyhole arm) replaces `the_helix_fallback_leaves_no_arm_uncut` and also covers the helix.
- `each_stated_style_cuts_a_strip_with_no_room_for_a_helix` (24 mm strip) is new.

| Code | Result |
|---|---|
| HEAD | the 2 tests are red: the arm cut ends at X -1.99; the strip gives no program |
| Injection: later plans only for none and ramp | the same 2 tests are red |
| My extra injection: later plans also for a centre-cutting tool | **green in this file** |

So this file does not hold the centre-cutting side. Only the byte compare of section 4 holds it now. I did not run the other test files with that injection. If you want a sentry for it, I can add one.

## 6. Tests

| Run | Result |
|---|---|
| core `--lib` (research, test-support) | 3077 passed, 8 failed, 16 ignored. The 8 are the known reds. |
| 66 integration files | 56 files green, 10 files red with 14 tests |
| mcp / cli / viz `--lib` | 43 passed / all passed / 778 passed, 3 ignored |
| clippy with the three features, `cargo fmt --all -- --check` | clean |

The 14 red tests were all red in the runs of 16a and 16b. Their panic texts are the same. No old test turns red.

Red files: `a_clearing_cut_holds_the_pass_load_g_adaptpassload`, `adaptive3d_emission_byte_parity` (5 tests), `a_job_with_each_finding_exports_and_names_it_k6`, `adaptive_plans_every_inset_piece_g_adaptpieces`, `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift`, `a_rest_entry_does_not_peck_through_cleared_air_d55`, `every_op_conforms_w4`, `every_op_keeps_its_toolpath_g_opgolden`, `geodesic_adaptive_keeps_the_research_geometry_s7_4`, `the_geodesic_preset_keeps_its_plan_s7_3`.

The core tests that need `heavy-tests` were compiled by clippy and not run.
