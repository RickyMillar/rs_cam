# Report 43: no wedge at the first ring of a Contour Parallel rough

Date: 2026-12-28. Base: `a7cedc39c`. Not committed.

## Result

The wedge is gone in each case of the design (at most one 0.5 mm cell stays). Each of these programs is faster than before,
except the channel rest rough (+5.0 s, ruling 3). The 22 gate programs are byte-identical, `rivmap100_live_0925` included. The new sentry
is green. All seven injections are red on the final code.

**The lead accepted the tree of round 2 as the final behaviour.** Two pockets with the Global order and a stepover of 12 mm take
243.3 s. The base takes 234.7 s (+8.6 s) and leaves wood there. The operator decides on this time and on the +5.0 s of the
channel before the commit ("Decision 1", "Decision 2"). Round 3 changes tests only, not motion.

## What changed

- `path.rs`: `entry_bore_rule` gives the bore rule also to Contour Parallel, but only for a tool with a core.
  `EntryBore::Helix` and `emit_bore_helix` have a new `floor_lap` value.
- `clearing.rs`: `grid_outlines` (shared); the Contour Parallel level makes the bore region from its material grid and gives
  it to each ring entry and each cleanup entry. `BoreAt` has `floor_lap`. `cells_with_a_ring_inside` (round 2, a flood of
  20 lines) finds the pieces that have a ring inside. Two unit tests hold it (`ring_inside_tests`).
- `level_contour.rs`: the strip pass calls `grid_outlines`. No change of behaviour.
- `adaptive3d/CLAUDE.md`: the rule and the sentry name; some text is shorter (3996 characters).
- New sentry `a_contour_parallel_rough_of_a_core_tool_leaves_no_wedge_g_cpwedge` (7 tests). New shared fixture
  `tests/common/bulk_pocket.rs`; `g_ringwedge` uses it.
- `g_centrecut`: see "Moved values".

## Differences from the design

1. **`floor_lap`.** The design ends each bore with one turn at the level. With that, two pockets (Global, 5.5 mm) took
   12.0 s more than the base, because the planner goes from pocket to pocket and enters each ring again. Now the bore has the
   turn at the first ring and at a ring with no ring inside it. The second part is the repair of round 2. It works per piece,
   so it holds for pockets of different sizes. Two tests of the sentry hold this value:
   `a_helix_turns_at_the_level_at_the_first_and_the_innermost_ring` (12 mm: 16 turns, 24 helix entries at a level) and
   `a_ring_between_two_rings_has_no_floor_turn` (5.5 mm: at most 16 turns; the tree has 0, because its entries are ramps).
2. The sentry reads the area with an inset of R/12 (0.75 mm). The design script uses 2 mm.
3. The shared fixture also holds the `cut` code and the mesh of a row of pockets.
4. The wedge measure of the sentry does not use a helix that ends at no level. The rim pass at Z 24.75 has such helices
   (end Z 24.748). They swing over the pocket, and the measure puts them at the floor (8.4 mm² that is not a wedge).
5. The session has no advisor tool, so there was no advisor call.

## Measurements

"Before" is `speed/cli_ws1`. "After" is `43/cli_after` (round 1). Round 2 (`43/cli_r2`) changes one row of this table:
the box at 12 mm takes 151.1 s, not 149.0 s. The other nine programs are byte-identical to round 1, and
round 2 gives no new core contact. The wedge is wood over the floor under the first rings (`meas.py`).
The time is feed + rapid in seconds.

| Case | Wedge before: mm², mm³ | After | Time before | After |
|---|---|---|---|---|
| Box, Global | 801, 5434 | 0 | 197.4+5.6 | 194.8+5.6 |
| Box, stepover 12 mm | 82, 110 | 0 | 148.9+6.3 | 142.7+6.3 |
| Box, By Area | 801, 5434 | 0 | 147.7+1.7 | 145.1+1.7 |
| Two pockets, Global | 920, 8542 | one cell: 0.25, 2 | 369.1+10.0 | 363.8+10.0 |
| Two pockets, By Area | 918, 9535 | 0 | 147.7+2.2 | 142.5+2.2 |
| Slot 140 x 26 mm | 1282, 4532 | 0 | 94.7+4.3 | 92.3+4.3 |
| 40 mm pocket | 993, 8030 | 0 | 55.9+4.5 | 52.6+4.5 |
| 28 mm pocket | 464, 6755 | 0 | 21.5+1.1 | 19.1+1.3 |
| Rest rough after the box | 214, 2097 | 0 | 5m53 (program) | 3m57 |
| Rest rough, 14 mm channel | 45.0, 610.1 | 0.2, 3.1 (one cell) | op 2 feed 32.7 | 37.7 |

- The one cell of "two pockets" is on the edge of the first ring sweep. The ramp program of the design has it too.
- Core contact findings: 40 mm pocket, 28 mm pocket and channel go from 1 to 0. No case gets a new one.
- In the rest rough after the box, op 2 now has nothing to cut. It gives the usual "Removes no material" warnings.
- Each core case with a ramp fallback now has one `safety.helix_inside_core` warning (fit 1.50 mm). It refuses nothing.
- Byte-identical: `yes`, `yes12` (centre-cutting tool), `plunge`, `ramp`, `chan_ramp`.
- Gate programs: 22 of 22 byte-identical with `g_ws1`. The Contour Parallel helix rough of `rivmap100` uses the 6 mm
  End Mill, which cuts at its centre.

### Stepovers and pockets of different size

Time is feed + rapid, in seconds. "Mixed" is two pockets of 60 and 110 mm. A bold value is slower than the base.

| Case | Base | Turn at each ring | First ring only (round 1) | First and innermost (tree) |
|---|---|---|---|---|
| Two, Global, 1.5 mm | 1031.9 | **1036.6** | 988.6 | 988.6 |
| Two, Global, 2.5 mm | 690.5 | 685.3 | 658.2 | 658.2 |
| Two, Global, 3.5 mm | 531.8 | **540.7** | 515.5 | 515.5 |
| Two, Global, 5.5 mm | 379.1 | **391.1** | 373.8 | 373.8 |
| Two, Global, 7.5 mm | 303.2 | **303.5** | 290.6 | 294.9 |
| Two, Global, 9 mm | 254.2 | **255.5** | 246.8 | 251.1 |
| Two, Global, 12 mm | 234.7 | **247.6** | **268.5** | **243.3** |
| Mixed, Global, 5.5 mm | 355.2 | not measured | 349.3 | 349.3 |
| Mixed, Global, 12 mm | 232.6 | not measured | 230.4 | 232.6 |

By Area and the slot are faster than the base at each of the seven stepovers. Base, then tree:

| Stepover | 1.5 | 2.5 | 3.5 | 5.5 | 7.5 | 9 | 12 |
|---|---|---|---|---|---|---|---|
| Two, By Area | 354.8, 349.5 | 250.6, 245.4 | 200.3, 195.0 | 150.0, 144.7 | 125.0, 120.1 | 111.3, 104.0 | 118.3, 110.0 |
| Slot | 113.3, 110.9 | 113.3, 110.9 | 99.0, 96.6 | 99.0, 96.6 | 98.0, 88.2 | 123.7, 120.9 | 123.7, 120.9 |

### The wood at narrow stepovers is not a wedge

With the inset of the sentry, the measure shows 3108 mm³ for two pockets at 1.5 mm (base 10395). The cause is the measure
together with the planned distance of the first ring. The rim pass at Z 24.75 follows the wall line, and the measure puts
those moves at the floor. The first ring runs 0.75 to 1.25 mm inside that line, so no ring cuts the strip. The base has
the same rim moves. With only the flat level cuts as the reference, 0 mm³ stays for two pockets (Global)
at all seven stepovers and for the slot from 1.5 to 7.5 mm. This also explains the pieces at 7.5 and 9 mm. There is no second fault and no new row.

## Decision 1: two pockets at 12 mm, +8.6 s

**Correction.** Round 1 said that the cleanup cuts air. That is wrong. That replay used a flat disc and did not have the
recessed core.

**Cause: the wood is real.** Level Z 20.625, before the cleanup. The cleanup starts for a cell more than 0.01 mm over the floor.

| Cell | Planner top | Replay with the core | Replay with a flat disc |
|---|---|---|---|
| X69 Y72 | 20.683 | 20.764 | 20.625 |
| X69 Y73.5 | 20.665 | 20.625 | 20.625 |
| X70.5 Y73.5 | 20.720 | 21.091 | 20.625 |

- On a 0.25 mm grid the post is up to 0.470 mm high, 4.25 mm² and 0.99 mm³ per pocket.
- The innermost ring has a radius of 0.75 mm. The points are 1.7 to 3.8 mm from its centre, so the core stays over them. The
  wood is the slope under the last helix turn (centre X69.75 Y70.5, radius 5.4 mm).
- It is not G-PLANSIMGAP: the planner does not hold wood that the path has cut, except 0.04 mm at one cell. At X70.5 Y73.5 it
  reads 0.37 mm too little wood. I did not find the cause of that.

**After the repair** no cleanup runs, and no post stays. The time that is left over the base is the time of 16 turns: 542 mm of
feed, 8.63 s (four levels, two pockets, two rings). The entries and the other moves have the same time as in the base.

What the 8.6 s cuts, measured at the end of the base program (the tree leaves 0):

- first ring: 163 mm², 221 mm³, up to 1.83 mm high near the wall (inset 2 mm);
- innermost ring: one post of 0.47 mm in each pocket.

Options:

1. Accept the tree. The lead accepted it: the added time cuts wood that the base leaves on the part. The operator decides on the time.
2. Give the innermost turn only where a post can stay. The lead refused it; not built. At 7.5 and 9 mm, in the box at 12 mm and in the mixed case
   at 12 mm, round 1 left no post, so the turn there buys nothing (2.2 to 4.3 s). Two pockets at 12 mm stay at 243.3 s.
3. No turn at 12 mm. The time is that of the base, and so is the wood.

## Decision 2: the channel rest rough, +5.0 s

`43/split.py` reads the feed time of op 2 for each 0.5 mm of motion.

| Motion of op 2 | Before | After | Difference |
|---|---|---|---|
| Cuts wood that stays today | 6.3 s | 6.5 s | +0.2 s |
| Cuts only other wood | 6.9 s | 12.3 s | +5.4 s |
| Cuts air | 19.5 s | 18.9 s | -0.6 s |
| Total | 32.7 s | 37.7 s | +5.0 s |

So 0.2 s cuts the wood that stays today, and the rest is 4.8 s: the longer ramp. That is over 1 s, so ruling 3 sends it to
the operator. For this time, 309.5 mm³ less wood stays on the part after op 2, and 13.3 mm³ stays in other places.
The core contact finding goes away.

## Injections (final code)

Injections 1 to 6 run the sentry `g_cpwedge` (7 tests). Injection 7 runs the unit tests of `clearing.rs` (3 tests in the filter).

| Injection | Result | Reason |
|---|---|---|
| 1. No rule for Contour Parallel | 6 of 7 red | wedge 968.1, 787.6, 5.2, 893.4 (By Area), 893.4 (Global) and 13.2 mm² (12 mm); limit 2 |
| 2. The ring entry takes `stamp_drape()` | the same 6 | the same areas |
| 3. The bore region is empty | 5 of 7 red | fit 0 mm; no helix at 12 mm; 0 turns, not 16 |
| 4. No core condition | 1 of 7 red | the centre-cutting test |
| 5. A turn at each ring | 2 of 7 red | 12 mm: 24 turns, not 16; 5.5 mm: 32 turns, limit 16 |
| 6. A turn at the first ring only | 1 of 7 red | 12 mm: 32 helix entries at a level, not 24 (the cleanup pass) |
| 7. `cells_with_a_ring_inside` does not read the piece | 1 of 3 red | the unit test with two pieces |

After the runs `path.rs` and `clearing.rs` are restored. `cmp` with the kept copies is equal.
On the base, before the repair, the sentry of round 1 had the same four reds as injection 1 had then.

## Tests

Round 3, on the final code:

- `g_cpwedge`: `ok. 7 passed; 0 failed`
- `g_ringwedge`: `ok. 4 passed; 0 failed`
- `g_centrecut`: `ok. 3 passed; 0 failed`
- core `folder_maps_name_real_files_f140`: `ok. 4 passed; 0 failed`
- core `--lib adaptive3d`: `FAILED. 133 passed; 6 failed; 7 ignored` (the same six names as on the base; two new unit tests)
- viz `--lib`: `ok. 778 passed; 0 failed; 3 ignored`
- mcp: `ok. 43 passed; 0 failed`
- clippy, workspace, all targets, `-D warnings`: exit code 0. `rustfmt --check`: clean on each changed Rust file.
- Programs: `43/cli_final` is a build of the final code. `two_12.0`, `cp12`, `mix_12.0` and `chan` are byte-identical with
  `43/cli_r2`. The 22 gate programs are byte-identical with `cli_r2` and with `g_ws1`.

Round 2, not run again in round 3 (the motion code is the same):

- `p22b`: `ok. 2 passed; 0 failed`
- `p39`: `ok. 4 passed; 0 failed`
- `d48`: `ok. 1 passed; 0 failed`
- `g_plansimgap`: `ok. 2 passed; 0 failed`
- `c4b`: `ok. 2 passed; 0 failed`
- `d55`: `FAILED. 0 passed; 1 failed` (as on the base)
- `k5_centrecut`: `FAILED. 7 passed; 1 failed` (as on the base: `a_refused_later_entry_moves_along_its_cut`)
- `a_rough_takes_one_pass_per_layer`: `FAILED. 0 passed; 1 failed` (as on the base)
- `adaptive3d_emission_byte_parity`: `FAILED. 1 passed; 5 failed` (as on the base)

In round 2 the messages of the reds were equal to those of the base.

Not run: the core full gate, the rest of core `--lib`, `g_restlevels`, the CLI tests, the viz `--test` targets, a GUI job.

## Moved values and breaks

- `g_centrecut`, Helix row: stepover 6 to 12 mm (design section 6), so that the row still tests a helix. The test now also
  asserts that only this row has a helix entry.
- No other expected value moves. No golden file changed.
- Break: a saved job with Contour Parallel, a core tool and a helix entry gets different G-code.

## Open points

1. The operator decides on the time: +8.6 s for two pockets at 12 mm, and +5.0 s for the channel.
2. **The planner reads too little wood at X70.5 Y73.5; no cause found.** Case: two pockets, Global, 12 mm, level Z 20.625, before
   the cleanup (code of round 1). The planner top is 20.720. The replay with the recessed core gives 21.091 (0.37 mm more).
   The flat disc gives 20.625. The point is 3.1 mm from the centre of the innermost ring, near the core step (radius 4 mm).
   Not checked: the radial table (`LUT_SAMPLES`) can smear the core step.
3. The centre-cutting tool keeps its corner wedge (sentry: 8.6 mm², 64.8 mm³). It belongs to row 42.

Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/43/` (`v1sweep.sh`, `table.py`, `table2.py`, `post.py`, `narrow.py`, `core.py`, `split.py`, `inj.sh`, `logs/`).

## Lead check, 2026-12-28

- Own replay with the recessed core (0.25 mm cells): box, two pockets, slot and channel leave no wood where the base leaves up to
  15.6 mm. Two pockets at 12 mm: 230 mm³ (up to 1.93 mm) to 0, feed 224.6 to 233.2 s. No cell is deeper than the base.
- Full check: clippy 0, fmt 0, demo job 0, 22 gate programs byte-identical, 117 named core tests, core `--lib`, viz 1787, cli 130,
  mcp 43. The reds are the same as at `a7cedc39c`.
- The commit waits for the answer of the operator on the time (+8.6 s and +5.0 s).
