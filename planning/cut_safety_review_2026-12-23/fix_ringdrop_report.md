# Repair 2: a dropped offset loop ends a pocket (G-RINGDROP)

State: 2026-12-23. The code is in the tree and is not committed. A dense contour Pocket clears its middle again. Rules
1 to 5 are done. Rule 4 ends at the diagnostics: the G-code header does not name the finding (queue row 6a).

## Cause

`cavalier_contours` 0.7.0, `core::math::line_line_intr`, tests `!v_pdot_u.fuzzy_eq_zero_eps(eps)`. It compares a cross
product (mm2) with `pos_equal_eps` (a length, 1e-5). Below that limit two short segments count as parallel:

- A crossing comes back as an overlap, or as an end of a segment, and not as the crossing point. A loop can stay open.
- `line_line_join` can put a half circle on an almost straight joint. That needs `2 s^3 < e d` (segment length `s`,
  offset distance `d`, limit `e`).

A second, rare cause is a slice that folds back by less than `offset_dist_eps`: the stitch gap is then over 1e-4 mm.
Commit da4ed5efd dropped the open loop, and the ring cascade ended there.

## What I built

- `polygon.rs`: `offset_loops` is the one owner of both closed offset doors. The library works in units of 1/1024 mm on
  the NORMAL path.
- A lost loop gets two retries, with a cleaned input and the join limits 1e-3 and 1e-2 mm. `loops_lie_at_distance`
  checks each retry. A loop that stays lost is dropped and counted.
- `ops/pocket.rs`: `uncut_reachable_area` measures what the tool can reach and no ring clears. The area goes to
  `truncated_core_mm2` and `geom.standing_material`. The Pocket does not refuse.
- Scallop: `offset_failures` in `RingCascadeMetrics` and `ScallopReport`, summed over the regions. It goes to
  `offset_library_failures` and `geom.offset_library_failure`.

### The scale is derived

The shortest segment is `FlattenPolicy::MIN_DEVIATION_MM` = 0.001 mm. The largest step is one tool diameter, 100 mm
(`ToolDimension::Diameter`, `ui_range`). `2 s^3 >= (1e-5 / K^2) d` gives K >= 707. The next power of two is 1024.

| Epsilon | In the scaled run |
|---|---|
| `slice_join_eps` | 1e-4 mm (retries: 1e-3, then 1e-2 mm) |
| `offset_dist_eps` | 1e-4 mm |
| `pos_equal_eps` as a length | 9.8e-9 mm |
| `pos_equal_eps` as a cross product | 9.5e-12 mm2 |

A unit test holds the library behaviour, so an upgrade that changes the condition fails. A second one holds the
derivation. A third one checks the distance of each normal-path ring of three dense cascades.

## Step 1 is enough: no `remove_redundant` on the normal path

612 dense cascades (release):

| Variant | Rings | Early ends with a core | Failures | Retries | Time |
|---|---|---|---|---|---|
| Old code | 5431 | 203 (worst 5441 mm2) | 557 | 0 | 51.4 s |
| Scale (chosen) | 7611 | 0 | 2 | 288 | 21.4 s |
| Scale and input clean | 7611 | 0 | 0 | 65 | 15.3 s |

The clean adds speed on dense outlines and removes the 2 failures. It also moves the two Scallop pins. The 2 failures
leave no core over the tool radius. I did not trace them to their outlines.

## Golden rows that moved, and changed pins

| Row | Before this stage | Now | Size and cause |
|---|---|---|---|
| Op golden, all rows | 43 changes, red | the same 43 changes, red | 0 rows moved by this stage |
| `transform_provenance_fingerprints` | 2 red | 2 red, same values | 0 |
| Scallop pins (2) | green | green, not changed | 0 |
| `pocket_L1` | 3664 | 9477 / `e7ac05248eacfe7d` | lost loops are back |
| `pocket_L8` | 29312 | 75816 / `c600933bc8aba4f3` | the same, 8 levels |
| `profile_L1` | 2250 / `2244082c8f811d8c` | 2250 / `1ea00c255c5b8fd4` | 12 points, 0.00009 to 0.00043 mm |
| `profile_L8` | 17993 / `828f38c8073fa3c4` | 17993 / `c9f8505bc955318c` | the same points, 8 levels |

Changed pins, by hand, in `perf_golden_depth_fingerprints.json`:

| Pin | Old | New |
|---|---|---|
| `pocket_L1` | 12068 / `c6cdcb2c67a32077` | 9477 / `e7ac05248eacfe7d` |
| `pocket_L8` | 96544 / `3f1ad26d10e5d09d` | 75816 / `c600933bc8aba4f3` |

**These differ from the values that the lead approved** (9738 and 77904). Those came from the variant with the input
clean. da4ed5efd moved 12068 to 3664, and this stage moves 3664 to 9477.

- The old pin is a defect. With scale 1, no loop check and no retry, the test gives 12068 / `c6cdcb2c67a32077` and
  96544 / `3f1ad26d10e5d09d` exactly. A probe of that cascade lists 79 rings: the wall and 78 more. They grow outside
  the wall, by up to 300 mm. Correction: my earlier message said 78 rings.
- The profile rows were red before and stay red (test stage). Each of the 12 joints turns by 0.003 to 0.016 degrees,
  under the 0.018 degree limit of the false "parallel" at 0.18 mm. The old points miss the 3 mm distance by up to
  1.2e-7 mm. The new points hold it to 4e-15 mm.

## Injections (final code, each restored and compared)

| Injection | Red |
|---|---|
| A: no retries | sentry 1, 3 of 3 (up to 2359 mm2 uncut). Sentry 2 and the unit tests stay green |
| B: no distance check on a retry | `a_retry_at_a_wrong_distance_is_not_used` |
| C: no area in the report | 3 tests of sentry 2 |
| D: Scallop does not count | `a_scallop_cascade_reports_a_lost_ring` |
| D2: the Scallop count is not recorded | the same test |
| E: scale 1 | the 3 new unit tests (sentry 1 did not end in 280 s) |

## Compute time (before: CLI of repair 1, or old `polygon.rs`)

Best of 6 runs, ms, release. The area check is in both sides of the pocket column.

| Outline, points | Cascade | Pocket | Area check alone |
|---|---|---|---|
| Circle, 300 | 0.67 to 0.69 | 2.98 to 2.97 | 2.1 |
| Circle, 1400 | 3.58 to 3.62 | 13.72 to 13.69 | 7.1 |
| Circle, 3000 | 5.94 to 5.74 | 28.69 to 28.37 | 10.5 |
| 7 waves, 300 | 2.18 to 2.16 | 8.73 to 8.58 | 4.4 |
| 7 waves, 1400 | 9.90 to 10.09 | 40.6 to 36.1 | 12.9 |
| 7 waves, 3000 (old code loses loops) | 25.9 to 29.0 | 235.6 to 93.9 | 20.9 |
| Two harmonics, 300 | 2.11 to 2.17 | 6.39 to 6.24 | 2.4 |
| Two harmonics, 1400 (old code: 3 of 19 rings) | 3.8 to 10.5 | 55.8 to 29.5 | 6.9 |
| Two harmonics, 3000 (old code: 3 of 19 rings) | 9.0 to 76.7 | 347 to 181 | 9.3 |

- Where the old code loses no loop, the cascade changes by -3.4 to +2.5 %, inside the 3 % limit.
- Over the limit: one single offset of 300 points, +5 and +8 % (0.006 to 0.009 ms), and a first step, up to +3.7 %.
- The area check is new. It is 36 to 69 % of the pocket kernel time where no loop is lost.
- Whole jobs, best of 7: `base.toml` 20.06 to 20.16 s (+0.5 %), rivmap100 +0.1 %, two pockets +2.7 % and -0.3 %.

## Machine time

`speed_gate.py`, 22 jobs, 24 toolpaths, rivmap100 and `base.toml` included: 16267 s to 16267 s. No row changes.

Dense pockets, 6 mm tool (`t3.py`). Each slower row clears wood that stayed uncut before:

| Pocket | Added time | Uncut before (mm2) | Uncut now |
|---|---|---|---|
| exact 2.0 / 2.7 / 4.0 | +136 / +104 / +66 s | 2803 / 3055 / 2803 | 0 |
| mine_1d 4.0 | +61 s | 2607 | 0 |
| mine_2d 2.0 / 2.7 | +81 / +62 s | 1226 / 1496 | 0 |
| mine_3d 2.0 / 2.7 / 4.0 | +209 / +157 / +108 s | 6368 each (empty program) | 0 / 0 / 1.8 |
| mine_5d 4.0 | +25 s | 606 | 0 |
| mine_6d 2.0 / 2.7 / 4.0 | +132 / +82 / +71 s | 2786 / 2168 / 3185 | 0 |
| the 8 that were complete | -1 to 0 s | 0 | 0 |

The 1.8 mm2 of mine_3d 4.0 comes from a stepover over the 3 mm tool radius. No loop is lost there.

Full job, 18 toolpaths: 35769 s to 35818 s. The final CLI gives the same bytes as the program that I timed.

- 16 toolpaths: +0 s. `Outline profile with tabs`: -1 s.
- `Finish tier 1 scallop`: 11075 s to 11125 s (+50 s, 0.45 %), 1636 mm more cut. **The added cut has almost no net
  use, and the old program lost no ring.** The next section gives the numbers.

### Where the 1636 mm of tier 1 come from

- Only 1 of the 21 regions changes: the largest, from 199 to 200 cascade rings (846 to 850 loops), +1335 mm in XY.
  The other 20 regions have the same rings, vertices, lengths and steps.
- No ring was lost. A probe ran the old offset and the final offset on the same input at each cascade step: 905 inputs
  on the old path, 909 on the new path. The loop counts are equal at each one (1139 and 1143 loops). Neither offset
  reports a loss, the new area check included. The largest area difference is 0.000002 mm2.
- One input gives another result: region 0, step 17, one loop of 50 mm. The old output has 2 more vertices and is
  0.0031 mm longer, with the same area. The new loop has 17 vertices and 12 arcs, not 19 and 14.
- That moves the slope samples of the next ring. The step is the smallest of the sampled steps. It becomes 0.3501 mm in
  place of 0.3551 mm at step 18, and 0.3327 in place of 0.3517 mm at step 19. The total inward travel stays the same
  (68.24 mm), so the region needs one more ring. A mean ring is 1232 mm long.
- It is not a mean slowdown. 14 runs of each code with a seed step changed by 0.0002 to 0.0008 mm: 13 pairs have the
  same length. In the other pair the new code is 325 mm SHORTER. Mean 245057 mm (old), 245033 mm (new).
  The old code by itself gives 244622 to 246598 mm in these runs, a spread of 0.8 %.
- Stamp of tier 1 on tier 0 (0.1 mm grid, the lead's `stamp.py`, the final program): the new finish removes 234.4 mm3
  that the old one left, and it leaves 228.4 mm3 that the old one removed. Deeper than 0.05 mm: 528 against 506 mm2.
- The removal of redundant input vertices is not in the normal path. With it the time was +58 s and +1652 mm.
- A return to 0.1 % needs a change of the stepover rule in `ring_generation.rs` (the smallest of the sampled steps
  jumps when one sample goes to another map cell). That is not in this stage.

Lost loops in the log of the full job: index 14 from 55 to 0, index 10 from 14 to 0, all others 0 before and after.

## Tests (final code)

- Sentry 1: `ok. 3 passed` (110 s). Sentry 2: `ok. 6 passed`.
- 106 folder sentries: 405 passed, 13 failed. All 13 are in the list of known failures.
- `adversarial_2d_campaign_r2`: `ok. 6 passed`. `folder_maps_name_real_files_f140`: `ok. 4 passed`.
- Core `--lib` (the touched areas): 1059 passed, 6 failed (p43, p44, 4 `planner_sim_dexel_parity`), all known.
- viz `--lib`: 778 passed. mcp: 43 passed. Clippy, workspace, all targets: exit 0.
- `perf_golden_depth_level_geometry`: red on the 2 profile arms only. Op golden: red, the same 43 changes.
- `cargo fmt --all -- --check`: red on one file of another session,
  `crates/rs_cam_viz/src/controller/tests/frame_time_after_generate_g_frametime.rs`. My files are clean.

## Open points

1. Ids that the G-code header does not name: `geom.standing_material`, `geom.offset_library_failure`.
2. `finish/unified_finish/band_kernels.rs:222` and `unified_finish.rs:1076` still drop the failure count. Not my files.
3. `RingGroup` cascades: `OffsetRingSet::offset_per_group` now has only a test caller.
4. `TRUNCATED_CORE_RESOLUTION` in `compute/toolpath_stats.rs` describes the Scallop measure, not the Pocket measure.
5. `ops/CLAUDE.md`: to stay under 4000 characters I removed the pointer to `tool_load/` for the drill gates.

## Breaks

- The motion of an op with an offset cascade can change (Pocket, Scallop, the finish planner).
- `truncated_core_mm2` can have a value for a Pocket. It stays `None` for a clear Pocket.
- `RingCascadeMetrics` and `ScallopReport` have one new field.

## Files

Changed, under `crates/rs_cam_core/`: `src/polygon.rs`, `src/ops/pocket.rs`, `src/ops/CLAUDE.md`,
`src/diagnostics/adapters/from_generation.rs`, `src/trace/narrate.rs`, `src/compute/execute/findings.rs`,
`src/finish/scallop.rs`, `src/finish/scallop/research.rs`, `src/finish/scallop/ring_generation.rs`,
`tests/fixtures/perf_golden_depth_fingerprints.json`.
New: `tests/a_pocket_clears_its_core_on_a_dense_outline.rs`, `tests/a_pocket_reports_an_uncut_core_g_ringdrop.rs`,
and this report.

Other files under `crates/rs_cam_core/src/session/` and `crates/rs_cam_viz/` are dirty at the end of this stage. They
belong to another session, and they appeared while I ran the tests. The last test runs can include them.
