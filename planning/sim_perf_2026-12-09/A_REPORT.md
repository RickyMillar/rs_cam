# Item A: one replay, no global twin. Report (STOPPED at step 2)

HEAD 1326a8d05. Implementer report. The lead note is at the end.

## Result

Item A is **stopped at step 2**. The stop rule of HANDOVER 7.4 fired. The
twin (`run.global_stock`, `stamp_playback_stock`, `SimCheckpointMesh::stock`)
**is still in the tree**. The evidence test is kept, and it asserts the
measured facts.

The finding: on a sloped move, the playback route (the twin) and the metric
route (the local stock) cut different heights. This difference does not come
from the map. It shows at a zero origin, where the map is the identity, and
it shows on a bare stock outside `run_simulation`: the two `dexel_stock`
routes differ, not the calls of `compute/simulate.rs`.
Ruling OR4 accepts only map differences (one `f32` rounding of the shift, and
one cell row on a fractional flip). So the scrub stock after item A differs
from the scrub stock of today by more than OR4 accepts.

## Paths changed

- `crates/rs_cam_core/tests/the_scrub_stock_is_the_mapped_local_stock_a.rs`
  (new; autodiscovered, so `Cargo.toml` has no new row).
- `planning/sim_perf_2026-12-09/A_REPORT.md` (this file).

No production file changed. No existing test changed.

Copies and logs: `~/.cache/rs_cam_simperf/a/` (`step1_table.txt` is the full
table, `step1_bare_probe.txt` the bare-stock probe, `test_step1.rs` the test).

## Step 1: the test

Eight fixtures, two or more toolpaths per group. The builders follow
`stock_carries_across_setups_s0.rs` and `stock_changes_apply_to_the_stock_s3.rs`.
The stock is 40 x 30 x 20 mm, the cell 0.5 mm, the tool a 6 mm flat end mill.

| Fixture | Content |
|---|---|
| `top_zero_origin` | identity group: a pocket, then a sloped ramp (z 20 to 16.3) |
| `top_odd_origin` | the same at origin (100.3, 50.7, -20.3), with depths 3.7 and 2.3 (no binary fraction holds them) |
| `pair_whole_cells` | identity group (pocket, ramp) + carried Bottom group (pocket, spot); D = 30 (60 cells) |
| `pair_fractional_extent` | the same with D = 30.3 (60.6 cells) |
| `stock_changes_s3` | a Remove extrude on the Top group and another on the carried Bottom group, each cut through after |
| `drill_top_and_bottom` | a flat drill on the Top group, a twist drill (`StandardTwist`) on the carried Bottom group |
| `added_material` | Top: Remove extrude, Add fill ("Filler A"), cut through it. Bottom: Add fill of the Top pocket ("Filler B"), cut into it |
| `lateral_between_z_groups` | Top, Front (lateral, two entries), Bottom |

For every checkpoint of a Z-axis group the test compares `cp.stock` (the
twin) with `map_stock_to_global(&cp.mesh_stock, &cp.mesh_frame, stock_bbox)`:

- the grid frame (rows, cols, origin, cell): equal in every checkpoint;
- every ray, segment by segment (enter, exit, slot);
- the slot table and `has_added_material`;
- `conservative_top` and `machined`;
- at a zero origin on an identity group, also the twin against the raw
  `mesh_stock` (the route alone, no map), and an assert that the mapped
  stock equals `mesh_stock` in every ray there (the map is the identity).

A second test, `the_two_stamp_routes_differ_on_a_ramp_on_a_bare_stock`,
runs the same ramp on two fresh stocks: `simulate_toolpath` (the playback
route) and `simulate_toolpath_with_metrics_with_cancel` (the metric route),
as the `Route` harness of the sweptslope sentry calls them.

The rounding bound is two `f32` epsilons of the largest |z| of the global box:
`2 * f32::EPSILON * 20 = 4.768e-6` mm.

## Step 2: the results per fixture

"Cells differ" counts the cells whose ray differs in any bit. The grid has
61 x 81 = 4941 cells; 61 x 82 = 5002 at the odd origin (the world extent
`100.3 + 40 - 100.3` is not exactly 40 in `f64`); 62 x 81 = 5022 for
D = 30.3. In `top_odd_origin` every cell differs in the last bit of its
`enter` (7.63e-7 instead of 0). In every Z-axis checkpoint of every fixture:
the segment count differs in **0** cells, the slot differs in **0** cells,
the slot table and the added flag are equal, and the mapped
`conservative_top` is never below its own ray top.

| Fixture | Checkpoint | Largest difference (mm) | Cells differ | Class |
|---|---|---|---|---|
| `top_zero_origin` | 0 (pocket) | 0 | 0 | equal |
| | 1 (ramp) | 1.103e-2 | 18 (rows 32 to 40) | **route (finding)** |
| `top_odd_origin` | 0 (pocket) | 7.63e-7 | 5002 | rounding |
| | 1 (ramp) | 6.031e-3 | 5002 | route + rounding |
| `pair_whole_cells` | 0, 1 (Top) | as `top_zero_origin` | 0, 18 | equal, **route** |
| | 2, 3 (Bottom) | 1.103e-2 | 90 | route (carried) + rounding (9.5e-7 on the Bottom cuts) |
| `pair_fractional_extent` | 0, 1 (Top) | as `top_zero_origin` | 0, 18 | equal, **route** |
| | 2 (Bottom) | 2.150 | 96 | fractional flip: 0 cells outside the one-row envelope |
| | 3 (Bottom) | 2.150 | 144 | fractional flip: 0 cells outside the one-row envelope |
| `stock_changes_s3` | 0 (Top) | 0 | 0 | equal |
| | 1, 2 (Bottom) | 9.54e-7 | 72 | rounding |
| `drill_top_and_bottom` | 0, 1 (Top) | 0 | 0 | equal |
| | 2, 3 (Bottom) | 4.77e-7 | 72 | rounding |
| `added_material` | 0 to 3 | 0 | 0 | equal (slots and slot table equal) |
| `lateral_between_z_groups` | 0 (Top) | 0 | 0 | equal |
| | 1, 2 (Front) | - | - | lateral: `cp.stock` rays equal `mesh_stock` rays (a clone) |
| | 3, 4 (Bottom) | 9.54e-7 | 72 | rounding |

"One-row envelope": each mapped segment end lies between the lowest and the
highest value of the same end in the twin rays of rows `r - 1 ..= r + 1` of
the same column, plus the rounding bound. The fractional flip shifts the
Bottom cuts by one row; the twin stamps the exact geometry. This is the
OR4 class.

`top_odd_origin` checkpoint 1: the map adds rounding (checkpoint 0 shows
7.63e-7), and the ramp adds the route difference. I infer the split from
checkpoint 0 and from the same ramp at a zero origin. The test has no
separate route probe at a non-zero origin.

### The finding (route, not map)

At a zero origin the map is the identity: `map_stock_to_global` of an
identity group at origin zero gives `mesh_stock` back in every ray (the test
asserts zero differing cells between the mapped stock and `mesh_stock` on
those checkpoints). On the ramp checkpoint the twin and the local stock
still differ:

- **Rays:** 18 cells, rows 32 to 40, by up to 1.103e-2 mm, in both senses.
  Example: cell (32, 18) twin 17.43309, local 17.428953; cell (33, 17) twin
  17.386137, local 17.391335. The segment count is the same.
- **`conservative_top` and `machined`:** on 515 cells of the ramp the
  playback route leaves `conservative_top` at 20 (the stock top) and
  `machined` false. The metric route lowers the bound (to 19.98, for
  example) and sets `machined`. Example: cell (9, 14), ray top 19.585,
  twin bound 20 and `machined` false, local bound 19.98 and `machined`
  true. Both bounds are at or above the ray top, so both are conservative.

The pocket checkpoints (plunge and level feeds) show no route difference.
The difference is on the sloped feed only.

**The bare-stock probe** gives the same rays: 18 cells, the same cells and
values (cell (32, 18): playback 17.43309, metric 17.428953), largest
1.1030197e-2 mm, no segment count difference. On the bare stock the bound
and `machined` differ on 517 cells (all with the metric bound lower), against
515 inside `run_simulation`. So the ray difference lives in the two
`dexel_stock` routes, not in what `compute/simulate.rs` passes (walk checks,
the rapid-checked variant, the global toolpath). The probe output labels the
playback stock "twin" and the metric stock "mapped".

This is not new with K0 to K2 as far as the tree shows: the S0 sentry
`stock_carries_across_setups_s0.rs` test 8 already says that the playback
stock "differs from the metric route in some edge columns (a pre-existing
difference, not an S0 one)" and does not assert equality. No sentry asserts
that the two routes are bit-equal on a slope:
`a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope.rs` measures each
route against a point-stamp reference with a tolerance. The
`dexel_stock/CLAUDE.md` invariant "Playback = `MetricAuto` bit for bit" does
not hold on this ramp. I did not check HEAD~3 (no worktree is allowed), so
I cannot say whether K0, K1 or K2 changed the size of the difference.

### `conservative_top` after the map (for the lead, if A resumes)

The mapped bound differs from the twin bound in most cut cells, in both
senses (for example `pair_whole_cells` checkpoint 2: 531 cells lower, 72
higher, largest 5.0 mm). Lower cells come from the route (the metric route
lowers the bound where the playback route does not). Higher cells come from
the carry: after a flip it sets the bound from the 3 x 3 neighbourhood of
ray tops. The mapped bound is never below its own ray top (0 cells in every
fixture). The air skip of the forward replay reads this bound only for a
high-side cut (`build_air_mip`, `dexel_stock/simulation.rs:334-335`: a
`FromBottom` replay builds no mip), and its skip is sound when
`ray_top <= conservative_top` (`dexel_stock/tile_mip.rs:23`). The mapped
stock meets that condition in every cell of every fixture. `machined` differs in every flipped group (the carry
clears it after a flip, `stock_carry.rs:213-219`).

## Step 3: not done

The twin is not removed. No budget pin, memo pin or viz reader changed. The
sentry injection of step 3 was not run. I ran one injection on the step-1
test itself: with `let mapped = (*cp.mesh_stock).clone()` (no map) it goes
red at the origin assert of `top_odd_origin`:

```
assertion `left == right` failed: origin u
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
```

I restored the file from `~/.cache/rs_cam_simperf/a/test_step1.rs` with
`command cp -f` and checked it with `cmp`.

## Step 4: the replay record (read only)

The forward scrub starts a new record at the toolpath boundary in both
designs. No record crosses the boundary.

1. Today the checkpoint stock is `run.global_stock.checkpoint()`
   (`compute/simulate.rs:2165`). `TriDexelStock::checkpoint` is `self.clone()`
   (`dexel_stock/mod.rs:188-190`). `TriDexelStock::clone` clones `z_grid`,
   and `DexelGrid::clone` sets `toolpath_cells: Vec::new()` and
   `toolpath_pools: Vec::new()` (`stock/dexel.rs:746-761`). So today's
   checkpoint stock **drops** the record. The viewer clones it once more
   (`rs_cam_viz/src/app/simulation.rs:268`, `cp.stock().clone()`), which
   drops it too.
2. A mapped stock is built by `TriDexelStock::from_bounds` inside
   `carry_stock_into_group` (`compute/stock_carry.rs:165`), whose grid starts
   with empty `toolpath_cells` and `toolpath_pools` (`stock/dexel.rs:838-839`).
   So it has no record either. Both designs give the replay the same state.
3. The viewer resumes at the checkpoint boundary: `pb.live_sim_move = cp_end`
   (`app/simulation.rs:272`), with `cp_end` the `end_move` of that boundary.
   In the replay loop the entry that starts at `cp_end` gets
   `local_start = current_live.saturating_sub(tp_start) = 0`
   (`app/simulation.rs:352`). Entries that end at or before `cp_end` are
   skipped by `tp_end > current_live` (`app/simulation.rs:336`).
4. `replay_moves` starts the record when `first_move <= 1` or when
   `toolpath_cells.len() != rays.len()` (`dexel_stock/simulation.rs:163-168`,
   `begin_toolpath` at 167). At the boundary both conditions are true.
   `begin_toolpath` clears and fills the record (`stock/dexel.rs:846-855`).
5. Inside one toolpath the record survives from frame to frame: the viewer
   takes the stock out of `playback.live_stock` (`app/simulation.rs:302-308`,
   `.take()`) and puts the same value back (`app/simulation.rs:376`). It
   moves the stock and does not clone it, so a continued range
   (`first_move > 1`, record length equal to the ray count) keeps its base.
   Item A does not change this path.

The step-4 stop rule does not fire.

## Budget and memo pins

Not changed (step 3 not done). `SimulationLoad::bytes_per_cell` before and
after for E = 4 and E = 9 is not computed. Item A did not reach the budget
step.

A fact for the budget work, if A resumes: `PrefixState::estimated_bytes_with`
(`compute/sim_prefix.rs:789`) counts a grid as `rays.len() * 32`, a typed
byte count, not a `size_of`. This is outside `budget/`, but it conflicts
with the rule of `budget/CLAUDE.md`.

## Tests run

| Command | Result |
|---|---|
| `--test the_scrub_stock_is_the_mapped_local_stock_a` (final, two tests) | `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.42s` |
| `--features test-support --test retract_intent_move_type_census_w6` | `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.00s` |
| the same with the no-map injection | `test result: FAILED. 0 passed; 1 failed; ...` (restored) |
| `clippy -p rs_cam_core --test the_scrub_stock_is_the_mapped_local_stock_a -- -D warnings` | exit 0 |
| `rustfmt --edition 2024 --check` on the new test | clean |

I did not run the nets, the viz tests or the full clippy: no production code
changed, and the new test is the only new target.

## Open points for the lead

1. **The decision.** OR4 accepts map differences only. Removing the twin
   also swaps the route of the scrub stock: on sloped feeds the scrub would
   show the metric-route stock (up to 1.1e-2 mm on 18 cells of this ramp,
   plus the `conservative_top` and `machined` of the metric route). Every
   other consumer (checkpoint meshes, `prior_stocks`, the gates, the carry)
   already reads the metric route, so after A the scrub agrees with the
   checkpoint mesh. The operator rules whether this route difference is
   accepted (an extension of OR4), or whether the route difference is fixed
   first.
2. **The route difference itself.** The invariant "Playback = `MetricAuto`
   bit for bit" in `dexel_stock/CLAUDE.md` does not hold on a sloped feed,
   and the playback route does not set `machined` or lower the bound on 515
   ramp cells. A sentry that compares the two routes bit for bit on a ramp
   does not exist. The test of this item pins the difference (the `Route`
   rows go red when the routes agree).
3. If A resumes: the step-1 digests of every mapped checkpoint stock are in
   `~/.cache/rs_cam_simperf/a/step1_table.txt` (`digest_mapped`), for the pins
   of step 3.
4. The `Retract` class of the stop rule: no fixture holds a `Retract` feed,
   so the test does not measure it. The census
   `retract_intent_move_type_census_w6` passes at HEAD (no generator emits
   one), so the playback-only stamp of a `Retract` feed does not reach a
   product toolpath today.
5. Comments that name `global_stock` in files I may not edit:
   `dexel_stock/mod.rs:108,115`, `dexel_stock/simulation.rs:171,217`,
   `dexel_stock/playback.rs:11,38,49`, `benches/hot_paths.rs:249`,
   `tests/playback_band_dispatch_s6.rs:9,143,360,442`,
   `tests/a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope.rs:64`. They
   need a rewrite when the twin goes.
6. Compile breaks that the removal will cause outside the named list (for the
   next brief): `rs_cam_viz/src/compute/worker/tests.rs` (lines 1753, 1767,
   1903, 1915, 2380 read `.stock`), the `SimCheckpointMesh` literals in
   `rs_cam_viz/src/controller/tests/the_gui_adopt_reads_the_rough_coverage_g_roughcov.rs:92`
   and `.../session_keeps_only_what_it_reads_w2e.rs:53`, the literal in
   `compute/sim_prefix.rs:1069` (unit test), `tests/stock_carries_across_setups_s0.rs:763`,
   `tests/lateral_scrub_playback_stock_g_lateralscrub.rs:258`,
   `tests/union_coverage_m1.rs:143` (`last.stock`), and the in-file tests of
   `compute/simulate.rs` (lines 3514, 3937, 3961).

## Lead note (2026-12-10)

- The route difference is not from K0, K2 or K1. The lead put the
  `e2089b491` versions of the five kernel files back for one run. The test
  passed with the same pins (18 cells, 1.103e-2 mm). The files of HEAD are
  back.
- No file of `rs_cam_viz` reads `machined` of a checkpoint stock (`rg`).
- `simulate_toolpath_with_lut_cancel` is the playback route. So constraint 6
  of item P takes its fallback: the plan carve uses the metric route.
- Decision of the lead: item A waits for an operator ruling (the question is
  at the top of `STATUS.md`). The run continues with P0, D, P and W2. The
  lead then builds A on the last tree as `A.patch` and measures it.
- The line "Playback = `MetricAuto` bit for bit" of `dexel_stock/CLAUDE.md`
  is false on a sloped move. It is an open point for the operator.
