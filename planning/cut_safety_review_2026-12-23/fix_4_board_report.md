# Repair 4: no rapid goes below the stock bottom (C-8, G-BOARDRAPID)

Base: `67b7574f0`. Built, not committed.

## Status

The lead changed the law after the first version (stage 4b): a rapid may go below the bottom where the same op cut the board before.
This report describes the final state.

- The law: the space below the stock bottom is unknown until THIS op cuts it. No stage reads unknown space as air or puts a rapid in it.
- Before: five places could write a rapid below the stock bottom. The brief named three of them.
- After: 91 job programs hold 78 rapids below the bottom. An independent replay proves all 78: an earlier fed move of the same op
  swept the space with the full tool. The count without proof is 0. The base has 109 with proof and 59 without.
- 45 of the 91 programs are byte-equal to the base, with the fresh 3D Rough (6636.91 s) and all fresh `m1` jobs.
- The 22 programs of the speed gate are byte-equal: 16273 s before and after.
- No golden and no expected value changed.

In this report Z0 is the stock top and the block bottom is Z-24.

## Step 1: what each reader did before (measured with `cli_3f`)

| # | Reader | Rapid below the bottom? | Emitted example |
|---|---|---|---|
| 1 | Air filter, `sample_is_air_for_tool` | yes | `t33`, floor 3 below, remaining stock: `G0 X78.000 Y7.000 Z-27.000` |
| 2 | Entry start, `rapid_to_entry_top` | yes | `m1`, fresh stock, helix: `G0 X29.531 Y7.037 Z-28.010` |
| 3 | Descent split, `entry_split_z` | yes | the sentry `a_rest_ramp_entry_of_a_surface_op_feeds_below_the_bottom`, red on the base |
| 4 | Rest ramp plunge without a ladder, `emit_ramp` | yes | `m4`, scallop on remaining stock: `G0 X20.000 Y10.000 Z-27.000` |
| 5 | 3D Rough entry, `plan_entry` | yes | `m4`, 3D Rough on fresh stock: `Z-25.500` and `Z-27.500` |

Differences from the brief:

- Readers 4 and 5 are new.
- Reader 2 reads `max_conservative_top_z_in_disc`. It does not read `clearance_scan`. The rapid goes below the bottom when an
  earlier pass of the same op cut below it, so fresh stock shows the fault too.
- Reader 1 made most of the faults. In `t30` it removed the fed pecks of a drill beside the stock. In `t26` it did the same to a
  pin drill.

**Frame.** The stock and the moves are in one frame. `m3` cuts the same profile face up at 0 and 90 degrees, and face down at 0 and
270 degrees. Each gave one `Z-27.000` for a floor 3 below, and none for a floor at the bottom.

**A through opening.** The law applies there too, because an empty column says nothing about the board. `m2c` cuts a through pocket
and then a profile 8 mm below: the base wrote `G0 X27.000 Y10.000 Z-26.182` in the opening.

**The live rapid check.** It is not changed. The grid holds no board, so it cannot see this fault. For three to five rapids below the
bottom beside the stock it counted 1. For the other cases it counted 0.

## What I built

The owner is `TriDexelStock` (`dexel_stock/mod.rs`):

- `rapid_limit_z(cx, cy, radius, end_z)`: the block bottom, or no limit (`f64::NEG_INFINITY`). There is no limit when the descent ends
  at or above the bottom (margin 1e-6 mm), or when the own cut is proved. A reader takes the `max` of this level and its own material
  top, then adds its own clearance. No reader decides about the proof.
- `own_cut_below_bottom` (private) is the proof. Each cell under the full disc must be on the grid, must have the record of a stamp
  (`machined`), and must hold wood with its top below the block bottom. One cell that fails keeps the limit.
- `every_cell_under_disc` (private) is the one disc walk of this proof and of `machined_under_disc`.
- `block_bottom_z` and `with_block_bottom(z)`: only the 3D Rough planner states it. Its grid starts at the model bottom, and a disc can
  go past its edge, where the material read sees only the cells on the grid.

`machined` is in the proof because the 3D Rough planner clears border columns that no tool cut.

**Deleted after the first version:** `is_below_bottom`, `EntryStockReplay::stock_bottom` and `DressupContext::stock_bottom`. The replay
prism of a fresh op goes below each move, and past each move by more than the tool. A place that the op did not cut has wood under the
disc, so the material top already holds the rapid. An injection confirmed it (no red test, equal programs after the deletion). 16 files
went back to their committed text.

The filter has `air_descent_hold` (`dressup/mod.rs`). A straight descent through air to a target in unknown space keeps its rapid down
to 2 mm (`PLUNGE_CLEARANCE_MM`) above the bottom, and feeds the rest. The split cannot do this beside the block, because it takes the
fresh stock top there.

## The 24 entries of the fresh 3D Rough

All 24 have the proof. 6 belong to the pocket before the rough (Z-25.6), and 18 to the rough (Z-25.5 to Z-33.5). 21 have an earlier fed
move at the same X and Y. The other 3 have none, but laps of the same op from another place swept their full disc:
`X20.000 Y7.000`, `X15.500 Y14.101` and `X16.834 Y41.672`, each at Z-31.000. The clearance over the own cut is 0.5 mm or more for all 24.

## The independent replay

`proof.py` (all programs) and `below()` in the sentry read the moves and the tool shape, and no stock. Each part of the tool below the
bottom must stand in the volume of an earlier fed move of the same op.

| Programs | With proof | Without proof | Least clearance |
|---|---|---|---|
| 91 programs, base | 109 | 59 | |
| 91 programs, final | 78 | 0 | 0.500 mm |
| 64 fresh programs with a boundary clip | 546 | 0 | |

The lifts out of the board all have the proof. The clip probe looks for one residual risk: the proof is read before the boundary clip,
so a clip could remove the lap that gave the proof. I found no such case. Each rapid above the bottom has the same risk.

## Injections (2026-12-24, each file restored and compared)

Sentry (12 tests):

| Injection | Window ends | Result |
|---|---|---|
| the bottom from `max.z` | 03:17:02 (start 03:12:04) | 3 red |
| margin on the wrong side | 03:18:03 | 1 red |
| test the target only | 03:19:03 | 1 red |
| **the centre column only** | 03:20:01 | 0 red, see below |
| **an empty column is a proof** | 03:21:00 | 3 red |
| **the limit removed** | 03:21:59 | 8 red |
| no proof at all (the first law) | 03:22:43 | 3 red |
| `machined` not read | 03:23:42 | 0 red, see below |
| reader 1, 2, 3 without the limit | 03:24:42, 03:25:41, 03:26:40 | 6, 2, 1 red |
| reader 5 (3D Rough) without the limit | 03:27:39 | 0 red, see below |
| replay prism without the block bottom | 03:28:38 | 0 red: I deleted the parameter |
| 3D Rough grid without the block bottom | 03:29:37 | 0 red, see below |
| no `air_descent_hold` | 03:30:36 | 1 red |
| reader 4 without the limit (lib test) | 03:31:41 | red |

On the product path the uncut wood under the disc holds the rapid too, so it hides some faults. Two new lib tests hold these alone
(03:43:56 to 03:51:23): the centre column only 2 red, an empty column 2, a place off the grid 2, the limit removed 3, no proof 2,
`machined` not read 1, reader 5 without the limit 1.

**One line has no red test:** `stock_bottom_z: Some(inputs.stock_bottom_z)` in `rough_3d.rs`. A product test of 3D Rough entries in an
opening and beside the block stayed green without it (03:55:22 to 03:59:09), so I deleted that test. The lib test holds the rule behind
the line, not the line. One more probe of reader 5 ran from 03:59:27 to 04:00:06, with both files restored and compared.

## Machine time (`total_runtime_s`, seconds)

Speed gate: 22 jobs, 16273 to 16273 s. All 91 programs: 45 are byte-equal to the base, and 46 differ. The
sum of the 46 changes is +8.2 s.

| Job | Before | After | Change | Reason |
|---|---|---|---|---|
| `m4` 3D Rough, fresh | 6636.91 | 6636.91 | 0 | byte-equal |
| `m1` fresh (6 jobs), `m4` 3D Rough remaining, `m4` scallop fresh | | | 0 | byte-equal |
| `t35`, and `m3` in four setups | 175.96, 128.19 | 176.26, 128.48 | +0.29 | A |
| `m1` remaining, inside, helix | 152.86 | 154.01 | +1.15 | B |
| `m1` remaining, off the side, helix | 168.36 | 170.08 | +1.73 | A and B |
| `m1` remaining, off the side, no entry | 164.14 | 164.72 | +0.58 | A |
| `m1` remaining, off the side, ramp | 233.06 | 233.64 | +0.58 | A |
| `t32` pocket past the stock | 1222.07 | 1234.76 | +12.69 | A |
| `t33` profile off the side | 164.14 | 164.72 | +0.58 | A |
| `t30` drill beside the stock | 24.06 | 27.69 | +3.63 | A |
| `t26` pin drill beside the stock | 5.02 | 6.39 | +1.37 | A |
| `m2`, `m2b` helix (5 jobs) | 314 to 339 | 315 to 340 | +0.80 to +1.15 | B |
| `m2c` level at the bottom, helix (3) | 368 to 370 | 369 to 371 | +0.84 to +1.25 | B |
| `m2c` level at the bottom, ramp (3) | 384.79 | 385.06 | +0.27 | C |
| `m2c` 3 and 5 below, helix or ramp (12) | 381 to 409 | 383 to 411 | +1.43 to +2.14 | A and B |
| `m2c`, no entry (9 jobs) | 367 to 406 | 358 to 403 | -9.44 to -3.00 | faster |
| `m4` scallop, remaining | 993.44 | 994.32 | +0.88 | A |

- **A: no proof.** The base went by rapid into the board, beside the block or in an opening of an earlier op, or it removed the cut
  there. These moves are fed now. `t32` has 4 such rapids into Z-27 and the fed side laps that the base removed.
- **B: the own cut of an op on remaining stock.** Its grid ends at the block, so it gives no proof. My estimate from the moves at
  300 mm/min is **19.7 s over 24 jobs, 0.26 to 1.15 s for each**. This is the time that a deeper grid can give back.
- **C.** 3 rapids ended at the exact bottom before a deeper target. They stop 0.5 mm above it now and feed that part.
- **No entry, faster.** The base fed these descents from a higher level. The rapid goes down to 2 mm above the bottom now.

**Live rapid count, `m2c` with the ball tool: 3 to 5, and 4 to 5.** It is not a new strike of the cutter. The stickout is 20 mm in a
24 mm block, so the collet nut meets the stock top (203 holder findings before and after). With a stickout of 35 mm the count is 0 for
both binaries.

## Feed in the board (the check of old open point 3; measured, not repaired)

Fresh profile, 6 mm flat tool, stated feed 1000 mm/min, `feed_max_rate` 3000, passes of 3 and 14 mm, 3 and 8 mm below the bottom:

| Place below the bottom | Feed optimisation on | Off |
|---|---|---|
| stock full above the cut | 1000 mm/min (109.1 of 111.4 mm; the rest 694 to 1094) | 1000 |
| at the block edge | 1000 | 1000 |
| beside the block | **3000 on 34.7 of 49.0 mm** (the rest 1000 to 1942) | 1000 |

So a cut in the board beside the block runs at 3 times the stated feed when the feed optimisation is on. The app does not offer the
feed optimisation for an op on remaining stock, so the case is a fresh op.

## Tests

Final tree, 2026-12-24, 04:00 to 04:56:

- Sentry: `test result: ok. 12 passed; 0 failed`. On the code of the first version it gave 9 passed and 3 failed.
- Core test programs: 99 ran. The red ones, all in `triage.md`, with the same values as before stage 4b:
  - `a_rest_adaptive_skips_the_cleared_levels...` (14.44 mm) and `a_rest_entry_does_not_peck_through_cleared_air` (2 strokes)
  - `transform_provenance_fingerprints`, 2 tests
  - `adaptive3d_emission_byte_parity`, 5 tests (371, 410, 1123, 1439, 841 moves)
  - `geodesic_adaptive_plans_the_research_geometry`
  - `a_geodesic_arc_end_reads_the_stock` (11.25 mm) and `engagement_is_unmeasurable_below_the_fresh_material_floor`
  - `every_op_keeps_its_toolpath`: 127 rows, equal to the 127 rows of `arcfeed/3ef/f1.log` (before the base commit), so this repair
    moves no row. The triage has 43.
- Core `--lib`, modules dressup, dexel_stock, adaptive3d, compute, session: `846 passed; 7 failed; 9 ignored`. Red: p43, p44, the four
  `planner_sim_dexel_parity_*`, `column_deviations_pointwise_against_flat_model`.
- Viz `--lib`: `778 passed; 0 failed`. Cli and mcp: all green.
- Clippy with the full feature list: exit 0. `cargo fmt --all -- --check`: exit 0.
- Not run: the core full gate, and `adaptive3d_planner_stock_xy_f027` and `adaptive3d_interior_cell_parity_f029` (heavy).

## Changed motion and breaks

- An op on remaining stock that cuts only below the block, beside it or in an opening, is now kept and fed. Before, the filter removed
  it. This is the change that `refute_C.md` states.
- New public fields: `EntrySafety::rapid_limit_z` and `Adaptive3dDepth::stock_bottom_z`. A caller must state each of them. The old test
  files got only these field lines.
- `FEATURE_CATALOG.md` has no claim that changes.

## Effect on C-9

C-9 is not repaired and not changed. `drill_hole_columns` (`compute/execute/drilling.rs`) removes a hole over an opening before a
dressup runs. `t29` gives the same bytes. A drill beside the block is a different case: its pecks were removed by the filter, and they
are fed now.

## Open points

1. **Feed beside the block.** See the measurement above: 3000 in place of 1000 mm/min in the board. It needs a repair of its own.
2. **An op on remaining stock** gives no proof for its own cut: 19.7 s over 24 jobs.
3. **Project curve.** `contact_tops` (`compute/execute/curve.rs`) drops a sample with no material under the tool. It is the same class
   as C-9.
4. **The live rapid check** does not know the board, so it does not hold this law.
5. **The split and the holder.** `entry_split_z` reads the cutter, not the holder. With a stickout that is too short, a rapid can take
   the collet nut into the stock. The base does this too, and the live check reports it.
6. The wiring line in `rough_3d.rs` has no red test (see the injections).
7. The agent rules ask for one advisor call before the first edit. My tool list has no advisor, so I made no call.

The drill pecks and the own cut of a fresh op (open points 2 and 1 of the first version) are closed by the new law.

## Files

Under `crates/rs_cam_core/`:

- New: `tests/no_rapid_ends_below_the_stock_bottom_g_boardrapid.rs`
- Source and folder files (14):
  `src/adaptive3d/clearing.rs`, `src/adaptive3d/mod.rs`, `src/adaptive3d/path.rs`, `src/adaptive3d/tests.rs`,
  `src/compute/execute/dressup_apply.rs`, `src/compute/execute/rough_3d.rs`, `src/compute/execute/volumetric.rs`,
  `src/dexel_stock/CLAUDE.md`, `src/dexel_stock/mod.rs`, `src/dressup/CLAUDE.md`, `src/dressup/air_cut.rs`,
  `src/dressup/entry_descent.rs`, `src/dressup/mod.rs`, `src/dressup/tests.rs`.
- `tests/drill_entry_dressup_g_wanaka_drill_ramp.rs`: only the line `rapid_limit_z`.
- Test files with only the line `stock_bottom_z: None` (23):
  `a_geodesic_arc_end_reads_the_stock_p22f2`, `a_geodesic_cap_survives_every_dressup_s7_4`,
  `a_geodesic_layer_opens_with_a_helix_bore_p22b`, `a_geodesic_slice_cuts_no_full_slot_sweep_p22f`,
  `a_geodesic_step_over_the_ceiling_is_cut_capped_d65`, `a_ramp_entry_keeps_to_its_planned_footprint_p39`,
  `a_rough_publishes_the_regions_it_leaves_d44`, `adaptive3d_boundary_clear_parity`, `adaptive3d_by_area_cells_confine_jobs`,
  `adaptive3d_by_area_matches_global_stock`, `adaptive3d_emission_byte_parity`, `adaptive3d_entry_coalescing_f038`,
  `adaptive3d_entry_stock_aware`, `adaptive3d_global_gate_drapes_below_floor`, `adaptive3d_keep_down_link_f038b`,
  `adaptive3d_plan_matches_merged_path_g_plansimgap`, `adaptive3d_planner_never_ahead_of_emitted_path`, `agent_search_coverage`,
  `end_to_end`, `geodesic_adaptive_holds_the_pass_load_c12`, `geodesic_adaptive_keeps_the_research_geometry_s7_4`, `param_sweep`,
  `wanaka_z_layer_render`.

Under `planning/`: `folder_notes/rs_cam_core__dressup.md` and this report.

Logs, jobs and programs: `/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/board` (`cmp_4b.txt`, `proof.py`, `clip.py`, `left.py`,
`feed3.py`, `inject.py`, `inject2.py`, `logs/`).
