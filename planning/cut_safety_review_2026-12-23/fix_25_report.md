# Fix 25 report: a cut that goes down into wood holds the plunge rate (25-A and 25-B2)

Base: `5bf0ddb47`. Contract: `brief_25b.md`. Nothing is committed and nothing is blessed.

## 1. Result

- **25-A** (`step_verdict` with the rules of HEAD): the 5 jobs are byte-equal to the base.
- **25-B2** is built for Geodesic Adaptive, the perimeter sweep, the waterline cleanup and Contour Parallel. Claim 1 is green.
- **Item 5** (the plunge term of `capped_step_factor` goes) is done. The largest position change is 0.049 mm, so I keep the removal.
- **Stop rule 3 is hit on the shelf: +26.1 s, limit 23 s.** I made no repair attempt. The other limits hold.

| Stop rule | Result |
|---|---|
| 1. positions, planner move count | holds: at most 0.049 mm, tolerance 0.1 mm; the planner move counts are equal |
| 2. claim 1 on the shelf | holds: 0 fast cut moves in wood over 0.5 mm |
| 3. added fed time | **shelf +26.1 s (limit 23): hit.** `riv2_geo` +40.4 s (54). `riv8_geo` +97.9 s (102) |
| 4. planning time | holds: rivmap100 +1.7 %, Wanaka back -0.3 % |

Before item 5, `riv2_geo` was over its limit too (+55.2 s, limit 54). Item 5 removes 15 s: the plunge term also slowed emitted moves that do not
go down fast.

The added shelf time is 22.3 s in wood over 0.5 mm, 3.8 s in wood to 0.5 mm, and 0 s with no wood. The 22.3 s alone is almost the limit. So a
different wood read does not solve it, unless fast descents stay (section 4). The operator decides on the numbers before a commit.

## 2. What I built

- `path.rs`: `Adaptive3dSegment::Cut { path, descents }`, with one flag for each emitted move. `descent_feed` is the one formula. `emit_cut_moves`
  writes `min(open cap or feed, plunge_rate x length / |dz|)` as the feed and the `feed_cap` of a marked move. It closes and opens the outer cap
  item in the annotations only. If the counts differ, it logs a warning and slows each descent of the cut.
- `clearing.rs`: the arm `Cut` of `stamp_emitted_segment` reads each move of `fed` before its own stamp and after the stamps of the moves before
  it. `meets_wood` is the read: conservative column top, tip plus profile height, allowance 0.5 mm (`LINK_DESCENT_NOISE_MM`). It reads only a move
  that is faster than the plunge rate at the op feed.
- `clearing.rs`: `StepVerdict`, `StepRead`, `step_verdict` (25-A) replace `admits_capped_split`.
- `capped_step_factor(ceiling, load, outer)` holds only the load law and the outer cap (item 5).
- `mod.rs`: `FeedCapSource::DescentRate3d`, key `descent_rate_3d`.
- `centre_clip.rs`, `level_contour.rs`: the new shape of `Cut`. `cuts.rs`, `kinematic_utilization.rs`: comments only. `p22a`: a row for the new source.
- `complete_level.rs` and `annotate.rs` need no change.

**Limit of the read.** The conservative top keeps the highest Z of a sloped sweep. So a slope that the tool cuts a second time can read as wood. The
error slows a move; it does not hide wood over the allowance.

The session has no advisor tool, so I made no advisor call.

## 3. Positions with the F words removed

| Program | Changed blocks | Largest deviation mm |
|---|---|---|
| shelf, `riv2_cp`, Wanaka back, Wanaka back + front | 0 | 0 |
| `riv2_geo` | 19 | 0.049 |
| `riv8_geo` | 19 | 0.049 |
| 22 gate programs | 0 | 0 |

A changed block is an arc that the export writes as lines at a cap boundary. The rapids are equal in each program.

## 4. Time

An exact replay of the G-code reads the wood of each move. "Fed" is distance divided by feed. `nc-time` holds the machine acceleration.

| Job | Fed s, HEAD | Fed s, 25-B2 | Added wood >0.5 / to 0.5 / none | `nc-time` | Capped moves |
|---|---|---|---|---|---|
| shelf | 779.5 | 805.6 (+26.1, +3.3 %) | 22.3 / 3.8 / 0 | 13m16 to 13m41 | 482 to 543 |
| `riv2_geo` | 1415.2 | 1455.6 (+40.4, +2.9 %) | 33.9 / 5.7 / 0.8 | 49m01 to 49m15 | 8785 to 10476 |
| `riv8_geo` | 311.9 | 409.8 (+97.9, +31.4 %) | 94.1 / 3.3 / 0.6 | 27m48 to 28m50 | 451 to 2347 |
| `riv2_cp` (stored rivmap100) | 1630.5 | 1663.5 (+33.1, +2.0 %) | 25.6 / 7.4 / 0 | 54m26 to 54m38 | 9511 to 10477 |
| Wanaka back, 18 mm rough | 1634.1 | 1634.0 (-0.1) | -0.1 / 0 / 0 | 61m15, no change (both roughs) | 19603 to 19602 |
| Wanaka back, 6 mm rest rough | 848.3 | 847.9 (-0.5) | -0.4 / 0 / 0 | same program | 16598, no change |
| Wanaka front, 18 mm rough | 1378.4 | 1377.1 (-1.3) | not split | 95m39 to 95m37 (back + front) | - |

The Wanaka changes come only from item 5. No Wanaka move gets a descent cap: its plunge rate is 2162 mm/min (18 mm) and 1781 mm/min (6 mm).

**Three wood reads, added fed s, and fast descents that stay in wood over 0.5 mm (count, highest Z rate mm/min):**

| Job | HEAD | Conservative top (decision) | Cell-centre top | No read |
|---|---|---|---|---|
| shelf | 60, 964 | +26.1; 0 | +20.6; 17, 899 | +26.1; 0 |
| `riv2_geo` | 1464, 2282 | +40.4; 14, 512 | +26.5; 178, 2004 | +43.8; 14, 512 |
| `riv8_geo` | 1895, 2282 | +97.9; 44, 1891 | +93.7; 76, 2017 | +98.4; 44, 1891 |
| `riv2_cp` | 701, 2245 | +33.1; 4, 1271 | +25.9; 47, 1930 | +33.9; 4, 1271 |

Only the cell-centre top gets the shelf under its limit. It leaves 17 fast descents in wood there. I do not recommend it.

What stays with the conservative top:

- `riv2_geo`: 14 moves at 502 to 512 mm/min. The cause is the rounding of F and of the coordinates.
- `riv8_geo`: 29 moves of helix-bore entries and 15 moves of rounding.
- `riv2_cp`: 4 links.

I found these causes on the program before item 5 (13 moves on `riv2_geo` then). The highest rates did not change with item 5.

`riv8_geo`, moves held at the plunge rate, by descent angle:

| Angle | Moves held, HEAD to 25-B2 | Cost s |
|---|---|---|
| under 5 | 0 | 0 |
| 5 to 20 | 2 to 455 | 4.2 |
| 20 to 45 | 4 to 1097 | 59.2 |
| over 45 | 2 to 403 | 35.3 |

**Gate programs:** 19 of 22 are byte-equal. The positions of the other 3 are equal.

| Program | `nc-time` |
|---|---|
| `adaptive3d.nc` | 7m54 to 7m55 |
| `base.nc` | 37m55, no change |
| `rivmap100_live_0925.nc` | 29m56 to 30m32 (+36 s, +2.0 %) |

**Links that go down faster than the plunge rate (not part of this change):**

| Job | Links | Into wood |
|---|---|---|
| shelf, `riv8_geo`, Wanaka back, Wanaka front | 0 | 0 |
| `riv2_geo` | 2 | 0 |
| `riv2_cp` | 11 | **9** (wood 0.73 to 1.52 mm) |

**Planning time** (surface map to toolpath, median of 3 alternating runs; 2 for the Wanaka back, sum of both roughs):

| Job | HEAD s | 25-B2 s | Change |
|---|---|---|---|
| `riv2_cp` (rivmap100) | 2.774 | 2.822 | +1.7 % |
| Wanaka back | 23.74 | 23.66 | -0.3 % |
| `riv2_geo` (not in the rule) | 8.755 | 9.209 | +5.2 % |

The `riv2_geo` time is in the last phase, not in the wood read: it is there with no read too. `trace/debug_trace.rs:533-542` (`add_annotation`)
sorts the full list at each add, and the job has more annotations now.

## 5. Claims

| Sentry | Fed cut descents into wood | Fast, marks ignored (injection 1) | Fast, 25-B2 |
|---|---|---|---|
| Claim 1, Geodesic Adaptive | 102 | 45, highest 1446 mm/min | 0 |
| Claim 1, Contour Parallel | 55 | 27, highest 1444 mm/min | 0 |

The plunge rate is 500 mm/min. My earlier sentry counted only the slice at HEAD: 31 of 78.

| Sentry | Capped moves | Remove nothing | Of these, no wood beside the disc |
|---|---|---|---|
| Claim 2, Geodesic Adaptive | 109 | 4 | 0 |
| Claim 2, Contour Parallel | 50 | 1 | 0 |

Claim 2 permits a cap beside wood within `cell x (0.5 + 1/sqrt 2)` past the disc. This comes from the planner cell, not from the result.

Unit tests (`clearing.rs`, `descent_mark_tests`): the marked moves are the slowed moves, with points that the drape and the chord lift add; a mark
needs wood that still stands; the read comes before the own stamp; a wrong count slows each descent.

## 6. Injections

Each restore is proved with `cmp`.

| Injection | Sentry | Unit tests |
|---|---|---|
| 1. the emitter ignores the marks | both claims red | 2 red |
| 2. the read uses the planner path (count differs) | claim 1 red, 8 moves | 4 red |
| 2s. same, count made equal | claim 1 red, 44 moves | 3 red |
| 3. the read comes after the stamp | **green** | 1 red |
| 4. the wood read always says yes | **green** | 2 red |
| 5. Contour Parallel does not pass the mark | both claims red for Contour Parallel | 1 red |

The sentry does not see injections 3 and 4. On its shelf, each fast descent meets wood, and the conservative top keeps the start height of a sloped
stamp. Only the unit tests hold these two rules. The brief expected claim 2 to go red on injection 4.

## 7. Tests

| Run | Base | 25-B2 |
|---|---|---|
| core `--lib` | 3131 passed; 8 failed | 3136 passed; 7 failed |
| 83 core test files | 14 red | 13 red |
| viz `--lib` | not run | 792 passed; 0 failed |
| viz `p29_10`, `g_readylimits`, `b6` | no base log | 1 failed in each (known names; same text as with 25-B) |
| `rs_cam_mcp`, `rs_cam_cli` | not run | all green |
| new sentry | - | 2 passed; 0 failed |
| workspace clippy, root command | - | clean |

- No new red. The 7 core `--lib` reds are on the known list. The 8th at base is the clock test `the_envelope_meets_its_time_budget`.
- After these runs I changed only one `;` and the unit test module, for clippy. The sentry and the unit tests ran again and are green. The 5 jobs are
  byte-equal again.
- **`p22f2` is green. This is not a width repair.** The test skips a move that has a `feed_cap`, and its wide move 1064 now has one.
- **`d44` is red at base with the same text:** "the rough does not state the corner stock that it plans and cannot cut". The published regions hold
  only the channel, and no corner of the wide pocket. The test expects at least one corner region. The text does not say why the region is missing.

Red texts that changed (all other red texts are equal to the base):

| Test | Old | New | Why |
|---|---|---|---|
| opgolden | 295 changed values | 294 | feeds; `ramp_geodesic` has 1291 moves (1290) and 2828.654 mm (2828.661) |
| opgolden, 15 `rest` cases, one value each | G-code hash | other hash | the cases are red at base; only the hash of the G-code changed |
| `p29_3` | 65 `StockRead3d` samples | 42, and 211 `DescentRate3d` | the new cap; same assertion |
| `p22a` | 883 moves, 153 capped | 883 moves, 210 capped | the new cap; same assertion |

Changed unit tests: `a_draped_step_is_capped_only_up_to_a_slot_and_never_when_deep_d65` is now
`a_lifted_step_is_cut_capped_or_split_by_one_rule_d65`. `a_capped_draped_step_descends_no_faster_than_the_plunge_d65` is now
`a_capped_step_factor_is_the_load_law_under_the_open_cap_d65`, because item 5 removes the term that it tested. The descent rate is now in
`descent_mark_tests` and in the sentry.

## 8. Why 25-B was refused

25-B set the cap on the planner step, in `step_verdict`. Two defects stopped it.

- Each cap closed the open cut, so the simplification and the stamp changed. Positions moved by up to 62 mm on `riv2_geo` and 2.15 mm on `riv8_geo`.
- `emitted_cut_path` drapes, simplifies and lifts the path after the verdict. So 20 emitted moves still went down fast into wood. The load read also
  gave 0 for slivers narrower than one 1.5 mm planner cell, and the waterline cleanup had no cap.

## 9. Breaks

- `Adaptive3dSegment::Cut` has named fields. `admits_capped_split` is gone. `capped_step_factor` has 3 parameters. All are crate-private.
- `FeedCapSource` has a new variant and the semantic trace has a new key, `descent_rate_3d`.

## 10. Open points

1. The operator decides on the shelf time (+26.1 s, limit 23 s).
2. `riv2_cp` has 9 keep-down links that go down into 0.73 to 1.52 mm of wood over the plunge rate. No rule holds them.
3. `trace/debug_trace.rs:533-542` sorts at each add (section 4).
4. Old text in files that are not mine: `adaptive/geodesic/CLAUDE.md:31` names `admits_capped_split`; `a_sample_states_its_cut_kind_p29_3.rs` says
   "The five sources"; `stock/sim_triage.rs:1968` has the old `MotionClass` sentence.

Logs, programs and scripts: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/25/`.
