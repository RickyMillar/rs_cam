# Row 42: the planner stamps the entry that ships

State, 2026-12-29: steps a and b are complete. Nothing is committed. No stop rule is broken.
Base: HEAD `3c5e9b4d7`, CLI `cut/speed/cli_r44`. Final CLI: `cut/42/cli_ff`, a clean `release-fast` build of the tree, byte-equal to `cut/speed/cli_r42`.
Scripts, logs and the final files (`final/`): `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/42/`.

## 1. Result

- One function, `path::write_style_entry`, writes each helix and ramp entry. The emitter ships its moves, the planner stamps
  its moves, and the core test reads its answer.
- The plan now stands where the real entry ends. A raised end is in the planner stock.
- The new finding text names each place where a cut starts above its planned start, with the volume of wood that stays.
- The machine time of the six jobs is equal or shorter. Collisions 0. No rapid meets wood.
- **One cost for your decision: `rivmap100` plans in 8.75 s, not in 5.16 s (+70 %).** `front`: +1.4 %. Section 7 corrects my earlier numbers.

## 2. What I built

Step a, part 1: the emitter arm moved into `write_style_entry`. The six jobs and the 22 gate programs are byte-identical.

Step a, part 2 (`adaptive3d/`):

- `clearing.rs`: `EntryReads`, `shipped_entry` and `stamp_entry` call the writer. `core_entry_refused` reads `shipped_entry`.
  `emit_style_entry`, `planner_entry_frame` and `emitted_entry_end` are gone.
- `entry_ramp.rs`: `RampRule` and `emit` are gone. `EntryRamp::Legs { legs, angle_deg }` holds the angle.
- `path.rs`: `entry_ramp_rule` and `emit_bore_helix` are gone.
- Only a peck ladder keeps the vertical envelope stamp. All entry stamps stay in the record of row 44.

Step b:

- `PlannerCursor::raised_starts` keeps each cut that starts above its planned start by more than the tolerance of the op.
  Cuts that follow each other without a gap are one start.
- `left_stock::start_wedges` reads the stock at the end of the plan. The result is `LeftStock::start_wedges` (`StartWedge`:
  position, height, length, volume). `stands()` is true when only a wedge stands.
- `toolpath_stats.rs`: one more sentence in the existing `geom.rough_left_stock` finding. No new code name, no new `LeftWhy`.
- `SUBSAMPLE_OFFSETS_FRAC` is `pub(crate)`, because the wedge read uses the sub-samples of the stamp. No kernel changed.
- The G-code of step b is byte-identical to part 2 (six jobs and 22 gate programs, with `cli_f`).

## 3. Differences from the design

- **The wedge box of `g_cpwedge` (64.8 mm3) holds no raised start.** I tried a helix and a ramp, with a core tool and with a
  centre-cutting tool. That wood is a strip between the first ring and the wall corner: 8.6 mm2, X32.2 to 47.4,
  Y32.2 to 44.6, up to 13.63 mm high; the pocket corner is (30, 30). So the sentry uses its own pocket.
  **No finding names it now.** `rough_left_stock` of the op is `None`. The project has one finding, `project.air_cut_high`.
- An entry ends raised only for a tool with a core and with the gouge probe. A centre-cutting tool always ends at the planned
  end. The chord lift raises the helix over a wall, and the descent limit of the core then holds the end up.
- A raised start also follows a link or a cut, not only an entry. The finding names these places too.
- My agent instructions ask for one advisor call before the first edit. This session has no advisor tool, so I made no call.

## 4. Sentry and injections

`tests/a_raised_start_is_stamped_and_named_row42.rs`, one test: a pocket of 28 mm, the 18 mm core tool, a helix, two levels.
One cut starts raised. 33.62 mm3 stay after its cut and 29.43 mm3 at the end of the plan. The finding names 30.45 mm3.
The planner stock equals the replay in each cell.

| Injection | Result |
|---|---|
| none | green |
| 7, the vertical column stamp comes back | red: 52 cells, worst 1.5611 mm |
| 8, the plan stands at the planned end | red: 41 cells, worst 1.3913 mm |
| 9, the raised starts do not reach the finding | red: no wedge |
| 10, the wedge is read directly after its cut | red: 31.67 mm3 named |

The margin of injection 10 is thin: 2.24 mm3 against a limit of 2.10 mm3. Each injection is restored (`cmp`).

## 5. The six jobs, base to new

| Op | Time s | Wood that stays, mm3 |
|---|---|---|
| `riv2_cp` | 2006.7 to 2002.1 | -1.68 |
| `riv2_geo` | 1815.7 to 1807.5 | +7.82 |
| `riv8_geo` / `shelf` | 526.6 / 812.6, same | 0 |
| `rest` Back bulk / Back rest | 1774.2 / 1158.5, same | 0 |
| `front` Front bulk | 1547.0, same | 0 |

- `riv2_geo` +7.82 mm3 is under the limit of 10 mm3. Section 5.1 explains it.
- Load over 2 ceilings: no change in each op. Ring jobs: 0.0 mm3 more wood at the walls in all six.
- 20 of the 22 gate programs are byte-identical. Section 5.2 gives the other two.
- No rapid meets wood in the base or in the new programs.
- The fastest steep descent in wood does not change in the six jobs. In `rivmap100_live_0925.nc` it is 672 to 673 mm/min.
- Wood of straight plunges: `riv2_geo` 284.2 to 286.8 mm3, `riv2_cp` 595.0 to 592.6 mm3. This tool cuts at its centre.
- No new entry becomes `NoCoreEntry` left stock. Front bulk has 515.2 mm2 of it in the base and in the new plan.

### 5.1 The new wood of `riv2_geo`

20 places hold 7.25 mm3 more than 0.2 mm above the base. 34 other places lose 4.15 mm3. Program frame; setup = program - 5.
The table gives the base move that cut the place. The new program does not make that move there.
The other 14 places hold 0.06 mm3 or less each; I did not check them one by one.

| Place | mm3 | Base move | Finding now |
|---|---|---|---|
| (103.65, 73.55) | 1.92 | entry helix; the new plan enters at the mirror site, where (103.65, 36.65) loses the same volume | none |
| (69.65, 62.25), (68.35, 63.55) | 1.46, 1.07 | cut run after the helix of the next row | listed |
| (72.35, 45.45) | 0.77 | entry helix | listed |
| (79.55, 76.35) | 1.19 | cut, a ring | counted, not listed |
| (83.15, 82.45), 1.135 mm deep | 0.66 | cut, the first ring after a helix | counted, not listed |

- No link that the plan drops left this wood. At (83.15, 82.45) the new helix stands at (83.020, 78.363), not at
  (83.138, 78.245). The ring starts in another cell and passes Y79.137, not Y79.520.
- **The planner stock shows the wood.** At these places the plan and the replay differ by 0.121 mm at most (base: 0.706 mm).
  Whole op, plan above the replay by more than 0.5 mm: 184 cells in the base (largest 2.416 mm), 0 now (largest 0.205 mm).
- Why no cut takes it: at (103.65, 73.55) less than one planner cell (0.5 mm) of wood stands above the cutter. The other named
  places stand with a drop record: the cut is shorter than Min Region Cut Length, or the Geodesic field does not fit.
- The finding lists the 12 largest places and counts the rest. The place of the last two named rows (6.25 mm2) is under the
  smallest listed place (7.2 mm2).
- **A small difference stays, plan below the replay.** The largest is the same as in the base, but more cells are low:

| Op | Cells low by over 0.02 / 0.05 / 0.1 mm, base to new | Largest, mm | Volume, mm3 |
|---|---|---|---|
| `riv2_cp` | 6 / 3 / 0 to 164 / 14 / 0 | 0.093, same | 0.05 to 0.23 |
| `riv2_geo` | 90 / 18 / 2 to 186 / 28 / 2 | 0.151, same | 0.34 to 0.48 |

  The cause of the added cells is the arc fit after the plan (tolerance 0.05 mm). With the arc fit off, the new plan has
  7 / 4 / 0 and 48 / 18 / 2 cells.

### 5.2 `base.nc` and `rivmap100_live_0925.nc`, base to new

| | `base.nc`, Back bulk | `rivmap100_live_0925.nc`, 3D Rough |
|---|---|---|
| Op time s | 1774.162 to 1774.155 | 606.718 to 601.730 |
| Wood that stays, mm3 | 0.00 | -0.47 |
| New wood over 0.2 mm | none | 0.37 mm3 on 1.1 mm2, deepest 0.551 mm at (34.05, 85.05) |
| Load over 1.05 / 1.25 / 1.5 / 2 ceilings, mm | 614 / 219 / 10 / 0, same | 592 / 265 / 46 / 2, same |
| Collisions, holder and rapid | 0 and 0, same | 0 and 0, same |
| Warnings | none new, none lost; two texts change (section 6) | no difference |

- The ladder op uses Contour Parallel, which has no load ceiling. The table uses the ceiling of `riv2_geo` as a ruler.
- Of the 5.0 s that the ladder op saves, 3.7 s are moves with no wood and 1.4 s are moves with wood.

## 6. Warnings

No warning code is new and none is lost. These texts change:

- Back bulk of `rest`, `front` and `base.nc`: "At 19 places a cut starts above its planned start, and 2057.3 mm³ of wood stays".
- Front bulk of `front`: the same sentence with 300 places and 1404.8 mm³.
- `riv2_geo` left stock: 240 places, 460.5 mm2 to 235 places, 425.0 mm2. Islands 84 to 85. `riv8_geo`: 159, 146.2 mm2 to 157, 145.0 mm2.
- The cleanup depth limit of Back bulk: 4.7567 to 4.7571 mm.

I compared the wedges, before I joined them (27 to 19 and 492 to 300), with a replay of the G-code by a flat tool. That replay does not model the core:

- Back bulk, 27 wedges: 24 agree. The other 3 are under the core.
- Front bulk, 492 wedges: 443 agree in height. 34 have wood above the planned line at another height. 15 have no wood in the
  flat replay (33.0 mm3 together). A replay with the core explains 12 of the 15 to within 0.1 mm.
- **Not explained: 3 or 4 small places of Front bulk differ by 0.20 to 0.36 mm**, for example (152.06, 85.31),
  (176.06, 80.44) and (209.06, 119.44).
- The base G-code leaves this wood too. Only the report of it is new.

## 7. Planning time and peak memory

**Correction.** The earlier version of this section gave `front` 38.13 to 38.06 s (-0.2 %) and `rivmap100` 5.16 to 8.49 s.
Those pairs are not valid: `cli_f` had the profile `release`, and the base `cli_r44` has `release-fast`.
I ran all pairs again with `cli_ff`: both sides `release-fast`, alternating, no cargo job of mine. The table has mean values.
The planner seconds are the sum of the 3D Rough ops.

| Job | Pairs | Planner s, base to new | Pairs, lowest and highest | Peak RSS, base to new |
|---|---|---|---|---|
| `front` | 4 | 37.76 to 38.30 (+1.4 %) | +0.9 %, +2.2 % | 2128 to 2128 MB |
| `rivmap100` | 6 | 5.16 to 8.75 (+70 %) | +64 %, +73 % | 800 to 804 MB (+0.5 %) |

`front` is under its limits (5 % and 10 %). The stop rule names only `front`, so I did not stop. The whole `rivmap100` run goes
from 20.3 s to 23.9 s. The load average was 8 to 15 in the `front` pairs, for both sides.

The cause is step a, part 2 (`cli_p1` 5.00 s, `cli_p2` 8.92 s; one run each, `release-fast`). I measured it with timers in a
scratch build of the profile `release`. The op has 332 helix entries with a 2 mm tool. They make 54 933 points, against 61 688 moves in the whole op.

- The writer computes the points in the planner: 1.51 s. The emitter computes the same points again later.
- The stamp of the real chords: 1.80 s. The base stamped one column for each entry.

Proposal, not built: the segment keeps the moves of the writer, and the emitter copies them and sets the feed. Then the writer
runs one time, which can save about 1.5 s here. The 1.8 s of the stamp is the price of the true path.

## 8. Tests

| Gate | Result |
|---|---|
| Core `--lib`, the last run | 3126 passed, 2 failed, 15 ignored |
| 3D Rough test files, lists `p1`, `p2` and `h1` | each red is a base red with the same panic text |
| Sentry of row 42; `findings_transport_join_h21`; sentry of row 44; F140 folder maps | 1, 3, 2 and 4 passed; 0 failed |
| Core clippy, `--all-targets`, three features, `-D warnings`; `rustfmt --check` of the 12 Rust files | clean |
| viz `--lib` | 797 passed, 0 failed, 4 ignored |
| cli, mcp | all passed; mcp 43 |

- `redcmp.py` compares each red and its panic text with the logs of row 44 (`cut/44/t_c1`, `t_c2`, `t_ch`). All are the same.
- The 2 reds of `--lib`: `column_deviations_pointwise_against_flat_model` and `a_fresh_level_cuts_the_band_of_a_sweep_region_p43`.
  `the_envelope_meets_its_time_budget` is a third red under load, in the base log too. It is green alone.
- No expected value of a test moves. No golden file changed.
- `adaptive3d/tests.rs` gives the new argument and the new fields; `findings_transport_join_h21.rs` has the new field.

## 9. Breaks

- New public field `LeftStock::start_wedges` and new public type `StartWedge`. Code that builds a `LeftStock` must give the field.
- The text of `geom.rough_left_stock` can hold one more sentence.

## 10. Open points for the lead

1. The planning time of `rivmap100` (section 7): accept it, or order the proposal.
2. The 3 or 4 places of Front bulk in section 6 that no replay explains.
3. The thin margin of injection 10 (section 4).
4. Front bulk and Back bulk leave 1404.8 and 2057.3 mm3 under raised starts. This row names the wood; it does not cut it.
5. The strip of `g_cpwedge` (section 3) has no finding. You put it in the queue as its own row.
6. Row 62 (`link_footprint_ok`) is not touched.
