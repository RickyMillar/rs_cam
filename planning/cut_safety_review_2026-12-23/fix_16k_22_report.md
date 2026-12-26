# Rows 16k and 22: report at a stop rule, 2026-12-26

**State: STOP. Row 16k is built, but it does not pass its proof. Row 22 is not started.** No commit. No golden is blessed.
The tree holds the code of 16k. The diff is `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/16k/16k.patch` (`D/` below is
that folder).

## 1. The stop

Stop rule (design, section 5): "a job gets a new `project.rapid_collision` line". 39 of the 163 board programs get more
lines, and a 3D Rough job on the terrain mesh goes from 0 to 69. There are three causes. Two are false lines. One is true.

| Cause | Where | True contact? | Evidence |
|---|---|---|---|
| A. The rapid ends below the block bottom | most board jobs (through cuts) | no | with the floor at the block bottom, `a_m1_fresh_60` goes 2 -> 0 and `m2b_v6` 1 -> 0 [M] |
| B. A groove of an earlier toolpath is under the tool | `m2_flat6.35`, second toolpath | no | 8 lines; 2 when the first toolpath is absent; 0 when the floor is also at the bottom [M] |
| C. The holder meets wood that stands | terrain mesh, 45 mm stickout, cut to Z -57 | **yes** | 69 lines at a 45 mm stickout, 0 at 70 mm; the shank diameter changes nothing [M] |

- A, the mechanism [C]: `union_cut_height_above` (`stock/dexel.rs:302`) holds a level at or above the ray bottom. A sample
  that is cut through reads `Cut(bottom)`. A tip below the bottom then reads as "in wood" in `wood_in_footprint`.
- B, the mechanism [I]: the record base of a rim cell is the area mean that the earlier toolpath left. A cut above that mean
  reads `Uncut`, so the read takes `conservative_top`, the full wall.
- `m2b_ball6` keeps 2 of its 3 lines with the floor at the bottom and no first toolpath. I did not trace these 2.
- I traced 4 of the 39 board jobs. For the others, cause A is inferred: in most jobs the count of new lines is the
  count of new rapids that end below Z -24. `clip_4adaptive3d_*_-9.3` does not fit (14 and 16 such rapids, +11 and +16).

### Cause C is a hazard, and the design excludes it wrongly

Section E3 says of the shank and the holder: "They were at the same Z at the same XY". That is correct for the position.
But a holder does not cut, so its wood still stands in the simulation. On the base the holder goes into that wood at the
plunge feed (500 mm/min). With 16k it goes there as a rapid. The base job is already bad (463 holder contacts, and the
program carries the warning), but 16k makes a bad contact faster.

The shank has the same class. An exact replay of the 6.35 mm shank over the 6 mm cutter:

| Job | Base | 16k | If each feed also clears the shank |
|---|---|---|---|
| terrain, stepover 3, level 6 | 82 | 121 | 0 -> 0 |
| terrain, the same with ramp entries | 2 | 36 | 0 -> 0 |
| terrain, stepover 1.2, level 3 | 0 | 0 | not run |

The last column agrees with the design: the shank was there before. The wood at the shank is still not cut wood.

## 2. A second red: the strategy advisor

`session::compute::tests::the_advisor_time_is_the_time_of_a_simulation_in_the_same_mode_p35` is red and is NOT a known red.
16k makes it red [M]: with the own-column rule switched off, the test is green with a gap of 0.00 %.

- `cap_only`: advisor 9193.07 s, simulation 8698.04 s, gap 5.69 %. The limit is 1e-6.
- Cause: the advisor times the planned path without the entry split. Before 16k the split changed nothing in this job.
- Effect: the advisor compares strategies with a time that is up to 5.69 % high here. The order of two strategies can be wrong.
- I changed neither the test nor the advisor. The repair is that `optimized_candidate` runs the same split. Do not widen the limit.

## 3. Decision for the lead

My recommendation, in this order:

1. **In 16k:** the own-column rapid must also be clear for the shank and the holder. Without that proof the descent stays as
   today. This removes cause C. It needs a design ruling, because it adds a stock read for the parts over the cutter, and
   section 5 forbids a stock read for the proof.
2. **In row 5d code** (not in my files): a `Cut` sample at the ray bottom holds no wood, and a sample that the running
   toolpath cut reads its cut also when that is above the record base. This removes causes A and B. It needs its own sentry.
3. **In the advisor:** run the entry split on each candidate.

The alternative for cause A, in my files only: hold the rapid at the block bottom. It loses a part of the gain on through cuts and
does not repair B or C.

## 4. What is built (16k)

- New `dressup/swept_column.rs`: the vertical interval that the tool of this operation swept at one XY. Only a fed move
  proves a floor. A rapid extends the open top and proves nothing.
- `dressup/mod.rs`: the entry split lowers a rapid to the own floor + `MACHINED_GROUND_CLEARANCE_MM`, or adds a rapid.
  `optimize_entry_descents*` take `timing: Option<&LinkKinematics>` and return `EntrySplitReport`.
- `machine/kinematics.rs`: `lower_rapid_saves_time`, the time rule.
- `entry_split_read_timing` in the findings and the stats. A machine edit drops a result that carries it.
- Break: the signature and the return type of the three `optimize_entry_descents*` functions.

## 5. Gates

| Gate | Result |
|---|---|
| Exact cutter replay, E1 and E2 (51 jobs) | 0 rapids in wood, base and 16k |
| Own-cut proof, 163 board programs | 2247 new low rapids in 83 programs, 0 without proof, least clearance 0.500 mm |
| Exact cutter replay, terrain mesh (3 jobs) | 0, 0 and 1 rapid in wood; **the 1 is on the base too** (section 7) |
| No new `project.rapid_collision` line | E1 and E2 pass. **Board and terrain FAIL** (section 1) |
| No job slower | pass: 0 of 51, 0 of 163, 0 of the gate programs |
| Gate programs, `speed_gate.py compare` | 13755 -> 13696 s; 15 equal, 6 changed as allowed; `base` NOT made |
| Golden `g_opgolden` | red as on the base; 219 changes against 173; 76 programs equal, 13 changed as allowed |
| Core `--lib` | `FAILED. 3061 passed; 9 failed; 15 ignored`: 8 known reds + the advisor test |
| Sentry G-PLUNGEAIR | `ok. 2 passed; 0 failed` |
| G-BOARDRAPID and G-RAPIDRIM | both ok; 12 and 9 passed (log `D/boardrapid.log`) |
| B7, G-PECKSPLIT, r2, stock aware, rampchord, am10, b2, h21, isoclip | ok: 4, 5, 2, 7, 1, 3, 4, 3, 7 passed |
| `transform_provenance_fingerprints` | 1 passed, 2 failed: known reds of the base |
| Clippy core (all targets, 3 features), then viz, cli, mcp | exit 0 |
| Format of each changed file | ok |

Clippy found one `panic!` in the new sentry. I added `clippy::panic` to the `#[expect]` of that test file.

Injections, each one red, then restored:

| Injection | Red |
|---|---|
| I1 the floor is the plunge target | both sentry tests |
| I2 0.3 mm below the own floor | both sentry tests |
| I3 no clearance over the own floor | the main sentry test |
| I4 a near XY counts as the same XY | unit test, G-PECKSPLIT (2), both sentry tests |
| I5 no check of the open top | 2 unit tests |
| I6 an arc counts as a vertical move | `a_full_circle_is_not_a_vertical_move` |
| I7 a peck retract is split | `a_peck_ladder_retract_stays_a_retract` |
| I8 no time rule | 2 unit tests and A5 |

## 6. Seconds

Plunge now, and plunge of row 17. Row 22 has no column, because it is not built.

| Job (straight entry) | Now | Now + 16k | Row 17 | Row 17 + 16k |
|---|---|---|---|---|
| pocket 3 | 417.29 | 414.43 | 428.31 | 418.08 |
| pocket 6 | 102.20 | 101.84 | 103.93 | 102.85 |
| profile 3 | 27.69 | 27.34 | 29.76 | 27.55 |
| profile 6 | 14.41 | 14.18 | 15.04 | 14.35 |
| 3D rough 3 | 561.46 | 561.41 | 563.00 | 562.90 |
| 3D rough 3 helix | 575.27 | 575.25 | 575.55 | 575.47 |
| 3D rough 6 | 150.76 | 150.73 | 152.03 | 151.98 |
| 3D rough 18 | 158.35 | 158.28 | 195.34 | 195.05 |

The other E1 jobs do not change. E2, before and after: 2D Adaptive 739.43, 738.87; with `slot_clearing` 2953.25, 2943.87;
project curve 69.80, 59.40; face 590.43, 585.14; pocket with boundary 152.22, 150.51; zigzag 612.44, 591.99; profile with tabs
33.49, 30.69; trace 21.67, 19.90; waterline 157.54, 155.48; parallel 156.70, equal.
Terrain mesh: 6611.55 -> 6116.36 (stepover 3), 5685.18 -> 5679.74 (stepover 1.2), 22699.81 -> 21682.67 (ramp).
Do not count the gain of the first and the third terrain job: a part of it is the rapids of cause C.

## 7. Moved test values and other facts

- B7: the stale set after a kinematics edit is `{DROP_CUTTER, DEEP_POCKET}`; it was `{DROP_CUTTER}`. The new two-level Pocket
  has a rapid that the time rule chose, so its moves depend on the machine. The one-level Pocket stays. Two tests have new names.
- No other expected value moved.
- 18 board programs print a zero-length `G1` after the new rapid (`G0 .. Z-4.944`, `G1 .. Z-4.944 F300`), because the own floor
  + 0.5 mm is the plunge target. It is safe.
- The terrain job with stepover 1.2 has one rapid in wood on the base AND on 16k: line 24820, to X48.250 Y42.000 Z-35.500,
  one replay cell of 0.05 mm, 2.50 mm high. 16k does not make it. It can be a needle of the replay map. I did not trace it.
- My first replay of E1 and E2 used the wrong block origin and gave false hits. The numbers here are from the correct frame.

## 8. Not done

- Row 22: nothing.
- The docs of 16k: `dressup/CLAUDE.md` (its last invariant is now wrong), the folder note, the rows of `QUEUE.md`.
- The gate program `base`; viz `--lib`, mcp and cli tests; the K4 test and the other tests of design section 6.
- The sentry has no job with a shank or a holder in wood. It must get one with recommendation 1.
- I have no advisor tool, so I made no advisor call.
