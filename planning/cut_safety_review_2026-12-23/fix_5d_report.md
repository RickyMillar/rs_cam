# Row 5d: report. The code and the docs are done; the lead runs the open gates, 2026-12-26

The code of sections 2 and 3 of the design and the docs of step 6 are in the tree. Section 7 lists the open gates.

## 1. The stop and the ruling

Ruling of the lead, 2026-12-26: the 26 silent contacts belong to row 23, and row 5d goes on. The lead traced each one in
the data: all stand below the 2.207-cell slack, the old check is silent on the same 26, and no old hit is lost.

The work stopped here before that ruling. The data of the stop:

Stop rule of the brief: "a true contact of your own check that gives neither a warning nor the information line."
It occurs, so the proof obligation "the new check reports each one" is NOT met. The ruling accepts this for row 5d.

The own check: 167 changed programs from 25 programs of `design16k`. In each one, one rapid goes 0.3 mm into the floor
(109 files) or 0.3 mm into a wall (58 files). The truth is `chkrap/r.c` with a 0.05 mm map and the radius as an argument
(`r2.c`). The old check is the new code with injection 4 (each candidate is a strike), not a build of the base commit.

| Cell | True contacts | Old check: warning | New: warning | New: line only | New: silent | Silent now, warning before |
|---|---|---|---|---|---|---|
| 0.2 mm | 167 | 165 | 165 | 0 | 2 | 0 |
| 0.5 mm | 167 | 143 | 140 | 3 | 24 | 0 |

- The old check is silent on the same 26 contacts. No contact that it reports is silent now.
- The wood of the 26 stands 0.3 mm (cell 0.2) and 0.3 to 1.0 mm (cell 0.5) over the tip. The slack of the high channel is
  0.44 mm and 1.10 mm. I did not trace each one; the lead did.
- The 3 "line only" contacts are wall entries of 0.01 to 0.03 mm in the 0.05 mm map, below cell/4 (ruling 2).
- False hits in these 167 programs, the two cells together: old 10578, new 0.

Open in row 23: to find these contacts, the sample read must also run below the slack. That change can add warnings.

## 2. What is built

- `DexelGrid::sub_sample_tops` and `TriDexelStock::wood_in_footprint` read the 16 samples of the running replay.
- `RapidClearanceCheck::verdict` gives `Clear`, `Undecided` or `Strike`. `settle_undecided` drops an undecided rapid only
  when the tool's own earlier cut proves it clear. The two walks use them.
- `SimulationResult.undecided_rapids` goes through the prefix cache, the project diagnostics
  (`VerdictKind::RapidRimUndecided`, INFO) and the app state. No collision count and no G-code header reads it.

## 3. Differences from the design

- The own-cut proof does not accept a `MoveIntent::Retract` feed: the metric walk does not stamp it.
- The line gives the position as `ContactFrame::text` does: 3 decimals and "(G-code frame)". cell/4 is rounded up to 0.01 mm.
- For a ball at a 0.5 mm cell, section 9 gives a missed entry of 0.160 mm. The line says 0.13 mm.
- The CLI prints the line under "Act on", as it prints each project verdict.
- I have no advisor tool, so I made no advisor call.

## 4. The sentry and the injections

New: `a_rapid_beside_a_wall_reads_the_samples_g_rapidrim`, 9 tests, debug, about 32 s:
`test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 31.63s`

| Injection | Red tests |
|---|---|
| 1 `wood_in_footprint` false | wall inside, rib, earlier toolpath |
| 2 `Uncut` reads the mean | wall inside, rib, earlier toolpath |
| 3a disc half a cell smaller | wall inside |
| 3b disc half a cell larger | wall outside, entry below the pitch, own groove, own-cut proof |
| 4 strike on the high channel alone | wall outside, entry below the pitch, own groove, own-cut proof |
| 5 `record_undecided` does nothing | own-cut proof, core tool |
| 6a proof accepts a floor above `end.z` | own-cut proof |
| 6b proof accepts a core tool | core tool |

I restored each file from a copy and compared it with `cmp`. While I wrote the sentry I changed two of its cases:
- The rib case stayed green on injection 1, because the low channel saw the rib. Its floor is now 1.5 mm under the tip.
- The first "undecided" case put the tool 0.01 mm into the round end of a groove, and each rapid was a strike. The case now
  stands 0.01 mm outside a straight wall.

No test covers the way of the line from the result to the diagnostics text. The CLI runs of section 6 show it.

## 5. The existing sentries (debug, one build)

Each `test result:` line has `0 failed`, except `p22_0c`. Passed / ignored:
`g_rapid6497` 4/0, `g_rapidplungetol` 7/0, `crest_s2` 4/0, `g_simcore` 5/0, `g_adaptrapidlift` 1/1, `entry_descent_profile_b2`
4/0, `air_filter_tool_aware_s3` 4/0, `g_centrecut` 3/0, `profile_link_ceiling` 4/0, `g_staletop` 1/1, `ses01` 3/0, `r1` 6/0,
`mor` 6/0, `d7` 4/0, `adopt_simulation_stores_prior_stocks` 2/0, `dep1` 9/0, `wp18` 4/0, `w0b` 7/0, `wp17` 2/0, `f040` 3/0.

`a_body_zone_meets_the_stock_p22_0c`: `FAILED. 4 passed; 1 failed`. The red is
`a_shank_wider_than_the_cutter_meets_standing_wood` (a false `FluteOverreach`), a known red of `triage.md` line 19.
I did not run it on the base tree.

Moved: G-STALETOP, now `a_descent_beside_two_overlapping_swaths_is_not_a_strike_g_staletop`. At gap 2.9 the old value is a
strike and the new value is an undecided rapid: the wood is outside the disc. Gap 3.1 still strikes.
The callers of `strikes(..)` in four tests now use `verdict(..) == RapidVerdict::Strike`, with the same expected results.

Core `--lib` filter `stock::`, before the diagnostics change:
`test result: ok. 270 passed; 0 failed; 0 ignored; 0 measured; 2806 filtered out`

## 6. The counts, `cli_f17` against the new CLI

| Job | Before | After | Line |
|---|---|---|---|
| a2500 at 0.2 | 3 | 0 | 3 rapids |
| 2D Adaptive (`adaptive_slot_off.toml`) at 0.4 | 1 | 0 | 1 rapid |
| `m_adaptive_slot` at 0.4 (not in the design) | 22 | 0 | 4 rapids |
| clip `-17.0_inside` helix, ramp at 0.2 | 1, 1 | 0, 0 | none |
| clip `-9.3_center` helix, ramp at 0.2 | 11, 11 | 11, 11 | none |
| clip `-9.3_inside` helix, ramp at 0.2 | 2, 2 | 2, 2 | none |

The motion lines are equal in each pair.

The 51 programs `*_16k.nc`, replayed in the metric walk at 0.2 and 0.5 mm: 0 hits in each one. One line in total:
`m_adaptive_slot` at 0.5 mm, 33 rapids. The old check gives 84 / 387 for it and 144 / 96 for `m_zigzag` and `m_pocket_zz`,
as section 10 says.

## 7. Open gates

The lead runs these gates. I have no result for them:

- Core `--lib` in full, viz `--lib`, mcp and cli tests, core clippy, the rustfmt check of the files changed before the
  sentry (the lead formatted three `.rs` files). `cargo clippy -p rs_cam_viz --all-targets -- -D warnings` ran with exit 0.
- The speed gate (22 programs, `adaptive_wave` included) and `simulate_s` on rivmap100.
- The line in the app and in MCP: compiled, not seen on a running app.

Done after the ruling: step 6, `src/stock/CLAUDE.md` and `src/dexel_stock/CLAUDE.md`. Each file has at most 4,000 characters.
I shortened file descriptions and dated history to make room. I ran no cargo command after the ruling.

## 8. Breaks

`RapidClearanceCheck::strikes` is gone; use `verdict`. `SimulationResult` and `ProjectEvidence` have the new field
`undecided_rapids`. The diagnostics JSON has the new verdict kind `rapid_rim_undecided`.

## 9. Evidence

`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/5d/`: `own.py`, `cmp.py`, `r2.c`, `truth.json`, `own.out`, `own_old.out`,
`out16k.txt`, `out16k_old.txt`, `inj/`, `sent/`, `ab/`, and the harness `zz_tmp_5d_replay.rs` (I moved it out of `tests/`).
The new CLI is `lead/cut/speed/cli_5d`.

## 10. Lead check, 2026-12-26

| Gate | Result |
|---|---|
| Core `--lib` | 3053 passed, the 8 known reds |
| 32 named core test programs | green, but `p22_0c` and `g_boardrapid` (both known reds). `g_adaptrapidlift` is green |
| Viz, 219 programs | 1787 passed, the 3 known reds |
| CLI and MCP | 173 passed, 0 failed |
| Workspace clippy, fmt, demo job | clean |
| 22 gate programs | equal motion. `adaptive_wave` loses its false `rapid_collision` line: 2 hits to 0; the exact replay at 0.05 mm finds 0 rapids in wood |
| Nut jobs, 16 | real hits 11, 11, 2, 2 stay; `-17.0_inside` 1 to 0 (two jobs); no other count changes |
| a2500, `adaptive_slot_off`, `m_adaptive_slot` | 3, 1, 22 to 0, each with the information line |
| rivmap100 at 0.5 mm, whole CLI run | 9 s before, 10 s after, one run each beside other jobs. No clean time measurement |

Not seen yet: the line in the running app. The lead looks at it after the app build.
