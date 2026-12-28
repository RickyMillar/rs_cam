# Row 56: report of part A (measurement) and part B (repair)

Base: `ad4eee46d`. Contract: `brief_56.md`. Scratch `W` = `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/56/`.
Nothing is committed. Sections 1 to 10 are part A, as the lead read them. Sections 11 to 18 are part B.

## 1. Result

- **Stop 2 is true.** The changed steps are over 1 % of the cutting length on all five jobs that hold a Geodesic op (1.11 to 2.19 %).
- **The fault is real.** With the wood behind the tool stamped, `step_load` reads a full slot of a 6 mm bit (0.5 mm cells) as 0.17 to 0.58.
  The 20 worst steps of all jobs are 20 of 20 over the ceiling in the replay. They take 2.5 to 3.8 times the ceiling at the full feed.
- **The read of the brief is not sufficient on short steps.** It is right for steps of 2 cells or more. Most steps of the planner are shorter.
  A step of 1 cell reads a full slot as 0.58 to 0.90. A step of half a cell reads it as 0.19 to 0.61.
- **The cost of the read of the brief is small:** between -9.8 s and +3.8 s for each toolpath.
- **It breaks a stop rule of part B:** more wood stays at some places (over 0.05 mm) on each job. Section 6 has the numbers.

## 2. The three reads

| Name | What it does |
|---|---|
| old | `step_load`, as it is |
| win | the read of the brief: a strip keeps its deepest value over the last `LOAD_WINDOW_CELLS` (2.0) cells of travel, inside the step |
| win+ | my addition: win, but the read continues level along the heading until it covers one whole window |

The cause: the old read samples each half cell, and a cell that an earlier sample passed counts only to the depth of that sample.
So a later sample sees half a cell of travel, and some lateral strips are empty. The first sample of an open run sees the full width, so that read is right.
The first step after a stamp has stamped wood behind it, so that read is too low.

## 3. Proof of the reads (part A, step 2)

A full slot, wood behind stamped, 0 to 90 degrees in steps of 5, three grid phases. The truth is 1.0. Each entry is lowest / mean / highest.

| Bit, cell (mm) | Step | old | win | win+ |
|---|---|---|---|---|
| 2, 0.25 | 10 cells | 0.086 / 0.519 / 0.848 | 0.875 / 0.987 / 1.000 | as win |
| 2, 0.5 | 10 cells | 0.000 / 0.557 / 1.000 | 0.500 / 0.961 / 1.000 | as win |
| 2, 1.0 | 10 cells | 0.203 / 0.538 / 1.000 | 0.500 / 0.965 / 1.000 | as win |
| 6, 0.25 | 10 cells | 0.292 / 0.391 / 0.583 | 0.917 / 0.994 / 1.000 | as win |
| 6, 0.5 | 10 cells | 0.167 / 0.444 / 0.583 | 0.917 / 0.994 / 1.000 | as win |
| 6, 0.5 | 1 cell | 0.117 / 0.246 / 0.497 | 0.583 / 0.751 / 0.904 | 0.901 / 0.966 / 1.000 |
| 6, 0.5 | 0.5 cell | 0.073 / 0.158 / 0.305 | 0.190 / 0.418 / 0.609 | 0.901 / 0.968 / 1.000 |
| 6, 1.0 | 10 cells | 0.042 / 0.569 / 0.833 | 0.833 / 0.988 / 1.000 | as win |
| 18, 0.25 | 10 cells | 0.236 / 0.299 / 0.417 | 0.972 / 0.997 / 1.000 | as win |
| 18, 0.5 | 10 cells | 0.222 / 0.330 / 0.444 | 0.972 / 0.998 / 1.000 | as win |
| 18, 0.5 | 1 cell | 0.106 / 0.221 / 0.378 | 0.678 / 0.752 / 0.849 | 0.939 / 0.975 / 1.000 |
| 18, 1.0 | 10 cells | 0.278 / 0.398 / 0.556 | 0.889 / 0.992 / 1.000 | as win |

- `W/table.txt` holds all rows.
- With the wood behind not stamped, the three reads agree (0.917 to 1.000 for the 6 mm bit at 0.5 mm).
- A pass of 0.2 D (truth 0.200, 6 mm bit, 0.5 mm cells, 10 cells): old 0.013 to 0.219, win and win+ 0.083 to 0.224.
- `chip_load_fraction` is a trapezoid and leaves out about one strip (cell / D). So each read is low on a narrow cut.
- Step length in the jobs, 10 / 50 / 90 %: about 0.24 / 1.0 / 1.6 cells. The 6 mm rest op has a median of 2.1 cells.

## 4. Changed steps (part A, step 3)

These counts are on the plan of the old decision. A step counts when the verdict or the factor differs.

| Job, op | Cutting mm | win: steps, mm, share | win+: steps, mm, share |
|---|---|---|---|
| `rest`, Back bulk 18 mm | 102489 | 617, 1189, 1.16 % | 3483, 3131, 3.05 % |
| `rest`, Back rest 6 mm | 34343 | 225, 324, 0.94 % | 274, 359, 1.04 % |
| **`rest`, whole job** | 136832 | 842, 1514, **1.11 %** | 3757, 3490, 2.55 % |
| `front`, Front bulk 18 mm | 82353 | 1243, 2339, 2.84 % | 5024, 5657, 6.87 % |
| **`front`, whole job** (holds the two back ops too) | 219185 | 2085, 3853, **1.76 %** | 8781, 9147, 4.17 % |
| **`riv2_geo`** | 35443 | 1261, 689, **1.94 %** | 5374, 2104, 5.94 % |
| **`riv8_geo`** | 11834 | 283, 198, **1.67 %** | 636, 343, 2.90 % |
| **`shelf`** | 10202 | 108, 224, **2.19 %** | 488, 662, 6.49 % |
| `riv2_cp` | 34415 | no Geodesic op, program unchanged | the same |

Classes with win:

| Op | `Cut` to `Capped` | Lower factor | `Cut` to `Split` | Higher feed |
|---|---|---|---|---|
| Back bulk | 316 | 301 | 0 | 0 |
| Back rest | 124 | 101 | 0 | 0 |
| Front bulk | 1011 | 232 | 0 | 0 |
| `riv2_geo` | 1094 | 167 | 0 | 0 |
| `riv8_geo` | 166 | 117 | 0 | 0 |
| `shelf` | 89 | 19 | 0 | 0 |

With win+ there is one `Cut` to `Split` (Back bulk, 0.7 mm).

**The second reader (C4 contour, `run_feed_cap`).** It gives one factor to a whole run, the lowest of its moves.
Moves with a lower factor of their own, win / win+: `rest` 950 / 1458 of 44332, `front` 986 / 1515 of 44968, `riv2_geo` 484 / 695 of 3979,
`riv8_geo` 0 / 0 of 701, `shelf` has none. I did not count the runs.

## 5. The replay (part A, step 4)

The replay removes flat discs from 0.1 mm columns in the emitted program. It uses no planner code. The true load is the wood over 1 mm of travel,
divided by Depth/Pass x D. On synthetic programs it reads a slot as 0.980 to 1.025 and a pass of 0.2 D as 0.192 to 0.208.
I matched the steps to the program by position: 98 to 99 % of the steps match, 93 % on the front op.

**The 20 worst steps of all jobs: 20 of 20 are real.** All are in Back bulk (18 mm, Z 12.38), and nearly all are the first step after a stamp.
The ceiling is 0.333. The old read is 0.136 to 0.351, win is 0.735 to 0.871, the replay gives 0.83 to 1.26. The feed is 3787 to 3999 of 3999.
Example: `old/rest.nc` line 18463, (301.68, 302.43, 12.38), 2.65 mm: old 0.303, win 0.871, replay 0.880, F3999.

| Op | 20 worst of the op over the ceiling: win / win+ | All matched changed steps (win) over the ceiling |
|---|---|---|
| Back bulk | 20 / 19 | 342 of 437 |
| Back rest | 19 / 18 | 109 of 214 |
| Front bulk | 18 / 7 | 411 of 1061 |
| `riv2_geo` | 20 / 20 | 796 of 1253 |
| `riv8_geo` | 10 / 14 | 182 of 274 |
| `shelf` | 11 / 15 | 56 of 97 |

So stop 3 is not true. On Front bulk most changed steps are not real, but their caps are weak: 903 of the 1061 read 1.0 to 1.1 ceilings.

## 6. What each read does to the programs (extra measurement, scratch CLI)

I ran the jobs again with win, then with win+, in both readers. This is a measurement for your decision. It is not a repair.
Fed time is length / feed, with no acceleration. "Over" is the length where load x feed is over 1.5 / 2 ceilings in the replay.

| Op | Fed time old, s | win | win+ | Over, old, mm | Over, win | Over, win+ |
|---|---|---|---|---|---|---|
| Back bulk | 1634.0 | +3.8 | **+181.7** | 200 / 109 | 43 / 5 | 11 / 0 |
| Back rest | 847.9 | +1.0 | **+89.3** | 1 / 0 | 0 / 0 | 0 / 0 |
| Front bulk | 1421.3 | +1.5 | +7.3 | 369 / 111 | 344 / 101 | 319 / 85 |
| `riv2_geo` | 1504.1 | -9.8 | +7.4 | 152 / 45 | 141 / 42 | 112 / 37 |
| `riv8_geo` | 412.7 | +0.2 | +0.4 | 3 / 0 | 3 / 0 | 2 / 0 |
| `shelf` | 805.6 | +0.4 | +2.2 | 2 / 0 | 2 / 0 | 2 / 0 |

- **win buys most on Back bulk:** 3.8 s remove 157 of the 200 mm over 1.5 ceilings. On Front bulk and `riv2_geo` it removes only 7 %.
- **win+ breaks the 60 s rule on `rest` (+271 s), and that time buys nothing.** The time on moves with a load under half the ceiling goes up by
  197 s (Back bulk) and 91 s (Back rest). I think that the cause is the one factor for a whole C4 run: one high read slows the run. I did not
  test win+ in the step decision alone.
- Time in air (no wood in 1 mm of travel) with win: at most +0.4 s (Front bulk). `riv2_geo` loses 7.8 s of air and one rapid. The other rapid counts do not change.
- **Wood that stays.** A changed verdict changes the stamps, so the path moves a little. Compared with the old program:

| Job | win: more wood, area over 0.05 / 0.2 mm (mm2), deepest (mm), volume (mm3) | win: less wood, volume (mm3) | win+: area over 0.05, volume of more wood |
|---|---|---|---|
| `rest` | 0.2 / 0.1, 1.18, 0.19 | 0.42 | 0.1, 0.16 |
| `front` | 633 / 3.6, 1.18, 133 | 188 | 636, 142 |
| `riv2_geo` | 50 / 10.1, 1.00, 10.3 | 33.4 | 75, 13.5 |
| `riv8_geo` | 49 / 0.8, 0.75, 7.5 | 7.1 | 111, 15.6 |
| `shelf` | 1.2 / 0.7, 0.52, 0.4 | 4.8 | 2.8, 1.2 |

The total goes down on four jobs and goes up by 0.4 mm3 on `riv8_geo`. The brief says "at any place", so its rule stops each version that I ran.
`front` here is the front setup only, in a solid block.

## 7. Overloads that no version of the read finds

In the old program some steps have load x feed over 1.5 ceilings while the read is under the ceiling. Length in mm, old / win / win+:
Back bulk 265 / 114 / 99, Front bulk 353 / 284 / 246, `riv2_geo` 163 / 121 / 81, `riv8_geo` 12 / 5 / 4, `shelf` 25 / 25 / 19.
So more than half of the overload on Front bulk, `riv2_geo` and `shelf` has a different cause. I did not find it. Two facts for a later row:
on Front bulk the missed steps are in the middle of a run (step 11 to 193 in my samples), and some reads there are 0.000 where the replay gives 0.36.

## 8. Row 62: a different cause (sweep at 0.05 mm, and code read)

- The link rule does not use `step_load`. `link_footprint_ok` probes a disc of `radius - cell` = 8.5 mm for the 9 mm radius.
- The wood that move 31339 cuts lies 8.51 to 9.00 mm from the line of the link. All of it is outside the probe. This is the second guess of the row.
- My sweep gives 2.61 mm2 in total: 1.87 mm2 is one pass high (4.12 mm), and 0.75 mm2 is 7.3 to 7.5 mm high.
- Not proved: that `link_footprint_ok` is the rule that admitted this link. `keep_down_excess` also admits held links, with the full disc.

## 9. Decisions for you (answered: section 11)

1. **Recommended: do part B with win in both readers.** It costs at most 3.8 s for a toolpath and removes almost all of the worst overload on Back bulk.
   You must accept the change of section 6 in the wood that stays, or give a limit in volume.
2. **win+ in the step decision only, win in C4.** It can find more of the short steps. It adds weak caps on steps that are not over the ceiling
   (Front bulk 4821 mm against 2456 mm with win). I have no run of this version, so its time is not known.
3. **Close the row as a note.** Then Back bulk keeps 109 mm of cut at more than 2 ceilings.

## 10. What I ran, and what I did not run in part A

- `cargo test -p rs_cam_core --lib table56` (scratch test, removed): `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3132 filtered out`.
  It also asserts that "old" is equal to `step_load` within 1e-12.
- Six jobs with the old decision, rc 0. The motion lines are equal to `lead/cut/w3/S3b` on all six. Six jobs with win and six with win+, rc 0.
- Not run: `riv8_noarc` (the same plan as `riv8_geo`), the 3D Rough gate programs, core `--lib`, viz `--lib`, clippy, planning time.
  No repaired code exists, so these gates have no subject.
- The rules ask for one advisor call before the first edit. This session has no advisor tool.
- The scratch build of part A is gone from `target/release-fast/`. Section 16 names the build that is there now.
- The scratch patch is `W/instr.py`; the patched sources are in `W/src_patch/`. The two source files are back to the bytes of HEAD.

# Part B

## 11. Result

- **The repair is in the tree, and no stop rule is true.** The planning time goes down: `riv2_geo` -7 %, `riv8_geo` -5 % against `cli_s3`. Section 15.
- The read: win+ in the step decision (`step_verdict`), win in the C4 run factor (`run_feed_cap`). Your rule chooses it (section 12).
- The rule for the wood that stays holds on all five jobs (section 13). `shelf` has small increases of the counts.
- The other stop rules: the longest job increase is +14.4 s (`front`, three ops). The largest air increase is +1.9 s (Back bulk), just under the 2 s limit.
- Expected test values: no green test went red. Four tests that were red before now have other numbers (section 16).

## 12. Which read

Fed time (length / feed) against old, s. "Over" is the length in mm over 1.05 / 1.25 / 1.5 / 2 ceilings in the replay.
"Low" is the change of the time on moves with a load under half the ceiling.

| Op | Old: fed; over | win in both: fed, air, low; over | **Chosen: fed, air, low; over** |
|---|---|---|---|
| Back bulk | 1634.0; 1090 / 527 / 200 / 109 | +3.8, -0.1, +0.3; 972 / 359 / 43 / 5 | +9.5, +1.9, +2.7; 678 / 224 / 11 / 0 |
| Back rest | 847.9; 23 / 2 / 1 / 0 | +1.0, 0, +0.7; 20 / 1 / 0 / 0 | +0.8, -0.2, +0.5; 19 / 0 / 0 / 0 |
| Front bulk | 1421.3; 2519 / 862 / 369 / 111 | +1.4, +0.3, +0.2; 2403 / 764 / 344 / 101 | +4.1, -0.3, +0.1; 2154 / 680 / 319 / 85 |
| `riv2_geo` | 1504.1; 875 / 322 / 152 / 45 | -9.8, -7.8, -10.7; 834 / 298 / 141 / 42 | -6.5, -7.3, -11.8; 668 / 236 / 113 / 37 |
| `riv8_geo` | 412.7; 132 / 30 / 3 / 0 | +0.1, 0, -0.1; 118 / 26 / 3 / 0 | +0.3, -0.1, -0.3; 99 / 20 / 2 / 0 |
| `shelf` | 805.6; 118 / 18 / 2 / 0 | +0.4, -0.1, -0.2; 87 / 15 / 2 / 0 | +2.2, -0.2, -0.6; 31 / 8 / 2 / 0 |

- The chosen version leaves less length over 2 ceilings on three ops and the same length (0) on the others.
- Against win, no toolpath gets more than 5.7 s longer. The low-load time goes up by 2.7 s at most. So both limits of your rule hold.
- `riv2_cp` has no Geodesic op. Its program is the same. The rapids do not change, but for `riv2_geo` (60 to 59).

## 13. The wood that stays

Volume in mm3 against the base. "Deep" is wood over 0.2 mm.

| Job | Net | New deep / deep that goes away | Deepest new place, mm |
|---|---|---|---|
| `rest` | -0.28 | 0.06 / 0.30 | 0.773 at (133.95, 142.55) |
| `front` | -79.60 | 2.37 / 12.22 | 0.956 at (487.75, 242.25) |
| `riv2_geo` | -25.81 | 4.00 / 25.93 | 0.995 at (32.25, 66.35) |
| `riv8_geo` | -1.31 | 1.48 / 1.70 | 1.184 at (10.05, 78.75) |
| `shelf` | -10.13 | 1.09 / 10.40 | 0.972 at (157.55, 158.95) |

With win in both readers `riv8_geo` breaks this rule: 0.38 new against 0.21 that goes away.

**The 1.18 mm places of `rest` and `front`.** Only win has them. The chosen version does not.
Each is a sliver at the rim of the tool. The edge of the tool passes some thousandths of a millimetre outside the point, so only the next higher level cuts it.

- `rest` (282.95, 111.25): top Z 8.403 old, 9.583 win, 8.403 chosen. 14 columns of 0.1 mm, 0.106 mm3.
- `front` (299.95, 128.85): top Z 17.005 old, 18.187 win, 17.005 chosen. 1 column, 0.012 mm3. The edge passes 0.002 mm inside the point in old, 0.001 mm outside in win.
- The deepest places of the chosen version have the same cause: `rest` 8 columns, 0.062 mm3; `front` 7 columns, 0.040 mm3.

**Islands and thin wood, old to chosen**

| Job | Islands (at a wall) | Area, mm2 | Tallest, mm |
|---|---|---|---|
| `rest`, `front` | 4 thin places, no change | - | 4.9, no change |
| `riv2_geo` | 90 to 90 (**41 to 42**) | 146.8 to 140.0 | 3.35, no change |
| `riv8_geo` | 34 to 33 (17 to 17) | 37.2 to 39.0 | 1.61, no change |
| `shelf` | **23 to 25** (**19 to 21**) | 1497.2 to 1493.0 | 17.50, no change |

- `shelf`: the ridge at (71.5, 37.0), 2.25 mm high and 7.2 mm2, goes away. Smaller pieces stay on the same wall: (72.0, 37.0) 2.00 mm, 1.8 mm2;
  (78.0, 37.0) 1.91 mm, 1.8 mm2; (60.5, 37.0) 1.89 mm, 1.5 mm2.
  **Only (72.0, 37.0) is new.** It lies 0.5 mm from the centre of the ridge that goes away, so I infer that it is a part of that ridge.
  The other two are in the base with the same height, width and area.
  The finding lists ten islands by place. The other islands (13 in the base, 15 now) have no place in the text, so I cannot name the two more.
- `shelf` also gets one new `project.thin_wood_stays`: 2.3 mm tall, 0.9 mm wide, 1.5 mm2, at G-code X157.5 Y159.0 Z-14.0, on the same wall.

## 14. The code

- `LoadWindow` (`clearing.rs`) is the one window. It owns `LOAD_WINDOW_CELLS`. `shipped_loads` and `step_load_on` both use it.
- `for_cells_under_tool` is the one loop over the cells under the tool. Both readers use it.
- `LoadReach` is the named argument for the difference. `WholeWindow` is for the reader that decides one step. `Move` is for `run_feed_cap`,
  which gives the highest load of its moves to a whole run. The reason is in the doc comment of each variant.
- `add_annotation` (`trace/debug_trace.rs`) puts an entry at its sorted place, after the older entries with the same key.
- No environment variable and no scratch switch is in the product. No break of a public shape.
- `adaptive3d/CLAUDE.md` names the window, the reach and the new sentry.

**Sentries**

- Lib: `add_annotation_keeps_the_order_of_a_stable_sort_row56`. It is red when the compare ignores the label. Two entries with the same key are equal in each field, so no test can see their order.
- Lib: `a_step_load_reads_a_full_slot_at_each_heading_row56` (the table of section 3).
- Session: `a_geodesic_cut_move_holds_the_pass_load_row56`. The highest load x feed is 0.4089, the limit is 0.4460, the ceiling is 0.3626.
- Injections, each restored and compared: the old read, 3 moves over (0.482, 0.474, 0.468). One sample as the window: the same 3 moves.
  `LoadReach::Move` in the step decision: 1 move over (0.464).

## 15. Planning time

Mean seconds from "Surface heightmap complete" to "toolpath complete", 0.5 mm, five alternating pairs. The base is `cli_s3`, measured again in each set.

| Job | Final build / base | Before the sorted insert / base | First version / base (one run) |
|---|---|---|---|
| `riv2_geo` | **8.58 / 9.23, -7 %** | 10.71 / 9.21, +16 % | 12.19 / 8.93, +36 % |
| `riv8_geo` | **2.18 / 2.29, -5 %** | 2.37 / 2.28, +4 % | 2.70 / 2.21, +22 % |

The limit of the lead is now +5 % or 0.5 s, the larger one.

- **Step 1, the read** (`clearing.rs`): dense blocks in place of hash maps, one window load for each step in place of up to five, and the cutter profile only for columns over the tip.
  After it, the level planning is equal to the base (`riv2_geo` logs its last level at 6.81 s, the base at 6.75 s, one run each).
- **Step 2, the sorted insert** (`ToolpathDebugRecorder::add_annotation`, `trace/debug_trace.rs`). The old code sorted the whole list at each new annotation, and it copied each label for each compare.
  More capped steps give more annotations (`riv2_geo` 7944 to 14316), and the cost grows with the square of the count.
  The time after the last level goes from 4.36 s to 2.24 s. The base takes 2.92 s there.
- The 0.5 s that I did not find before was part of this sort too. My copy of the code outside the repository gave 1.46 s for it, and the product shows about 2.1 s.
- The base has the old sort, so part of the gain is not from this row. I did not measure the base with the sorted insert.
- The two steps change no output. The G-code bodies are equal, and the annotation lists of `riv2_geo` (14316) and `riv8_geo` (4052) are equal to those of the old sort.

## 16. Gates

| Gate | Result |
|---|---|
| Six jobs | rc 0 |
| 22 gate programs against `g_r59` | 20 equal, 2 differ (below) |
| Core `--lib` | `FAILED. 3144 passed; 7 failed; 16 ignored`, the 7 known names |
| 57 test files of your filter | 47 green, 10 red, all 10 names known |
| New sentry | `ok. 1 passed; 0 failed` |
| Lib filter `debug_trace row56 a_short_move row27 the_step_reads_tell a_lifted_step` | `ok. 13 passed; 0 failed` |
| viz `--lib` | `ok. 795 passed; 0 failed; 4 ignored` |
| Core clippy, all targets, three features | rc 0 |
| `rustfmt --check`, my four Rust files | clean |

**Order of the runs.** Core `--lib`, the 57 files, viz `--lib`, the 22 programs and the full set of six jobs ran before the last two edits.
These edits are a type annotation that clippy refused, and the sorted insert. After them I ran again: the new sentry, the lib filter, clippy,
`rustfmt --check`, the final build, and `riv2_geo`, `riv8_geo` and `shelf` (G-code bodies equal).
`target/release-fast/rs_cam_cli` is this final build.

**The two programs.** `base.nc`: +9.5 s (2031.1 to 2040.6), rapids equal, the length goes up by 97.7 mm. This is Back bulk.
`rivmap100_live_0925.nc`: one more header line, a triage WARNING from `ad4eee46d` (`g_r59` is older). The body is equal.

**The 10 red files.** Each is red on earlier builds too (`55/t_N`, `25/t_base`, `triage.md`, `fix_5d_report.md`). I changed no expected value and no golden file.

- Same text as before: `a_body_zone_meets_the_stock_p22_0c`, `a_clearing_cut_holds_the_pass_load_g_adaptpassload`,
  `a_derived_rest_rough_cuts_only_the_leftovers_d44`, `pocket_lift_bridge_b1`, `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`,
  `adaptive3d_entry_coalescing_f038` (178 of 197 entries, 165 s; the first version made it time out).
- Red before, and the numbers move with this row:
  - `adaptive3d_emission_byte_parity`: the two geodesic cases, 884 to 1173 and 1550 to 1850 moves (I paired these from sorted text).
  - `every_op_keeps_its_toolpath_g_opgolden`: only `adaptive3d/ramp_geodesic`, 1291 to 1435 moves, 2828.654 to 2829.27 mm, 9 rapids in both.
  - `every_wide_step_has_a_named_source_p22a`: the moves with a stock read cap, 12 to 86.
  - `geodesic_adaptive_keeps_the_research_geometry_s7_4`: moves 919 to 1031, 1895 to 2216, 992 to 1101.
- The cause of these four is the same: more steps get a cap, so a run is cut into more moves.
- In core `--lib`, the geodesic parity numbers move by 1 to 2 cells (1362 to 1363, 198 to 200).

## 17. The overload that no read finds: diagnosis only

I took the steps in the old program where all three reads are under the ceiling and the replay is over 1.5 ceilings.
I split the wood that the replay removes in three parts: under the floor of a tool that goes down, a thin layer at the front (0.5 mm or less), and other wood at the front.

**Measured.** The overload is mostly wood under the floor of the tool, not wood at its front.

| Median | Steps | Replay | Floor | Thin front | Other front | Read |
|---|---|---|---|---|---|---|
| Front bulk | 189 (239 mm) | 0.395 | 0.262 | 0.024 | 0.115 | 0.132 |
| `riv2_geo` | 104 (48 mm) | 0.426 | 0.271 | 0.020 | 0.144 | 0.140 |

- The read agrees with the front part.
- Without the floor wood, 168 of 189 steps (Front bulk) and 77 of 104 (`riv2_geo`) are under the ceiling.
- 96 steps of Front bulk go down themselves. The other 93 have a neighbour that goes down in the same 1 mm of the replay. On `riv2_geo` it is 29 and 75.

Five of the worst steps for each op (line in the old program):

| Op | Line, place | Slope | Read | Replay | Floor | Thin |
|---|---|---|---|---|---|---|
| Front bulk | 75888 (463.96, 179.88, 14.48) | 0.21 | 0.141 | 0.590 | 0.435 | 0.040 |
| Front bulk | 77348 (249.46, 57.70, 15.04) | 0.19 | 0.117 | 0.656 | 0.436 | 0.032 |
| Front bulk | 74931 (456.11, 145.36, 14.41) | 0.17 | 0.047 | 0.565 | 0.410 | 0.031 |
| Front bulk | 51712 (216.05, 231.34, 20.97) | 0.11 | 0.133 | 0.574 | 0.319 | 0.074 |
| Front bulk | 76896 (343.41, 117.84, 14.48) | 0.08 | 0.153 | 0.590 | 0.409 | 0.050 |
| `riv2_geo` | 17649 (28.60, 87.11, -11.60) | 0.00 | 0.000 | 0.904 | 0.817 | 0.087 |
| `riv2_geo` | 17648 (28.29, 87.31, -11.35) | 0.00 | 0.000 | 0.606 | 0.573 | 0.033 |
| `riv2_geo` | 5893 (56.52, 59.81, -5.48) | 0.21 | 0.181 | 0.653 | 0.502 | 0.037 |
| `riv2_geo` | 5743 (60.42, 68.30, -5.60) | 0.25 | 0.141 | 0.648 | 0.446 | 0.051 |
| `riv2_geo` | 11048 (53.39, 81.96, -7.62) | 0.26 | 0.125 | 0.638 | 0.501 | 0.027 |

**The reason in the code (read only).**

- In one sample of half a cell, a descent of slope 0.2 goes down 0.05 to 0.1 mm. `clearance` is 0.5 mm in both jobs.
  So the test `top <= floor + clearance` drops all the floor cells.
- The window keeps the deepest wood of each strip. It does not add the wood along the travel, so floor wood cannot add up.

**Your candidates**

- "The load is read only for `in_engaged_run` or `shape_split`": false here. `in_engaged_run` is true for all these steps.
- "`clearance` removes a thin layer": true, but for the floor. The thin front layer is only 0.02 of the load.
- The planner stock and the order of the runs: I found no sign of them. I did not exclude them.

**What I infer.** The end teeth cut the floor wood, so the replay volume shows a higher side load than the side teeth take.
G-DROPFEED holds only the vertical rate. On Front bulk a slope of 0.2 at F3999 is 800 mm/min, and I read a plunge rate of 1702 mm/min or more, so it adds no cap.
**Not explained:** line 2772 of `riv2_geo` keeps a front part (read 0.208, replay 0.644, floor 0.265).

## 18. What I did not run

- The test files outside your name filter, and the matching files that need a feature. You run these.
- `riv8_noarc`, the GUI, and any cut on the machine.
- After the sorted insert: the full core `--lib`, the 57 test files, viz `--lib`, the 22 gate programs, `rest`, `front` and `riv2_cp`.
- The planning time of the base with the sorted insert.

## Lead check, 2026-12-29

- **My own load replay** (`cut/56/leadchk/load.c`, 0.2 mm columns, windows of 1 mm; no code of the agent). Length over 1.05 / 1.25 / 1.5 / 2
  ceilings, mm. Back bulk: old 1091 / 517 / 195 / 85, chosen 648 / 195 / 3 / 0; the highest load goes from 3.68 to 1.90 ceilings; fed time +9.5 s;
  the total wood is equal. `riv2_geo`: old 2489 / 386 / 164 / 42, chosen 2267 / 268 / 117 / 30; -6.5 s. I did not replay the other jobs.
- Six jobs with my own build: each G-code body is equal to the program of the agent. One new warning line: `project.thin_wood_stays` on `shelf`.
- Full check `r56`: clippy, fmt, demo, release 0; 22 gate programs, 1 differs (`base.nc`, Back bulk); 298 named test files; viz, cli 130, mcp 43.
- **One new red, not in the name filter of the agent:** `a_descent_into_wood_holds_the_plunge_rate_g_dropfeed` (2 tests). It said that its fixture
  sets no arc fit, but arc fit is on by default, and the new path has an arc. I set `arc_fitting = None` in the fixture. Both claims hold. No expected value moved.
- **One known red is green now:** `g_boardrapid`, `a_3d_rough_entry_goes_down_in_its_own_cut_only`. The Ramp plan enters a second time below the bottom again.
- The other 3D Rough test files: known reds only. Three files hit the 200 s limit on a busy machine; they are green in the full check and in a run alone.
