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

## Steps 3 and 4 (implementer, 2026-12-10, HEAD a438167c5)

The twin is removed. The change is in the tree, not committed (the lead
saves it as `A.patch`). `git status --short -- crates/` was empty before the
first edit. Copies of every edited file before the edit:
`~/.cache/rs_cam_simperf/a2/orig/`. Logs: `~/.cache/rs_cam_simperf/a2/logs/`.

Known and accepted for this patch (brief): the scrub stock now comes from
the metric stamp route. On a sloped move it differs from the playback-route
stock of HEAD (18 cells of the ramp fixture, up to 0.011 mm; about 515
cells in `conservative_top` and `machined`). No stamp kernel changed.

### What went

- `SimCheckpointMesh::stock` (the field). New:
  `SimCheckpointMesh::scrub_stock(&self, stock_bbox: &BoundingBox3) ->
  TriDexelStock`. A lateral checkpoint (`stock_local_to_global` is `Some`)
  gives a clone of `mesh_stock`; a Z-axis checkpoint gives
  `map_stock_to_global(&mesh_stock, &mesh_frame, stock_bbox)`.
  `stock_local_to_global` stays; its doc now names the frame of the scrub
  stock.
- `compute/simulate.rs`: `stamp_playback_stock` (the second replay), the
  `global_bbox` local of `run_simulation_memoized`, the `global_bbox`
  parameter of `cold_prefix_state`, the `lateral_playback` parameter and the
  twin clone of `push_checkpoint` (its `#[expect(too_many_arguments)]` went
  too: 7 parameters now, so the expectation was unfulfilled),
  `global_drill_ops` (written only by `stamp_playback_stock`; its one reader
  was `let _ = global_drill_ops;`). `playback_direction` stays: `SimBoundary`
  reads it.
- `compute/sim_prefix.rs`: the fields `PrefixState::global_stock` and
  `PrefixState::global_drill_ops`, and the `grid(&self.global_stock)` term of
  `estimated_bytes_with`.
- `compute/stock_change_apply.rs` (NOT in my file list; the decided design
  names "the global arm of `apply_group_stock_changes`", which lives here):
  the `global` parameter, the global arm, `edits_to_global`, and the
  `stock_min` parameter (only the global arm read it). The signature is now
  `apply_group_stock_changes(stock, group)`.
- `budget/estimate.rs`: the term `checkpoint_stock`. See "Budget" below.
- `compute/stock_carry.rs`: two doc comments only (`group_is_lateral`,
  `map_stock_to_global`).

### Each reader and how it reads now

| Reader | Before | Now |
|---|---|---|
| `rs_cam_viz/src/state/simulation.rs` `SimCheckpoint::stock()` (the viz accessor) | `&self.core.stock` | gone; `SimCheckpoint::scrub_stock(&self, stock_bbox) -> TriDexelStock` wraps the core call |
| `rs_cam_viz/src/app/simulation.rs`, the scrub reset | `cp.stock().clone()` | `cp.scrub_stock(&session().stock_bbox())` |
| `rs_cam_viz/src/app/mcp/simulation.rs`, the 6-view composite export | `cp.stock()` (a borrow) | `&cp.scrub_stock(&stock_bbox)` (a temporary grid; `stock_bbox` was already in scope) |

The viz has no cache of the scrub stock. The reset moves the new grid into
`playback.live_stock`. The MCP export drops its grid after the render.

### Tests whose expectation changed

| Test | Old | New | Why |
|---|---|---|---|
| `tests/the_scrub_stock_is_the_mapped_local_stock_a.rs` `the_scrub_stock_is_the_mapped_local_stock` | twin vs mapped stock, classes `Equal`/`Rounding`/`Route`/... | `digest(cp.scrub_stock(..))` == the pinned step-1 digest, for 26 Z-axis checkpoints (28 checkpoints, 2 lateral); lateral: scrub rays == `mesh_stock` rays; scrub == `map_stock_to_global(..)` in rays, bounds and `machined`; no bound below its ray top; identity map at a zero origin | step 3 of 7.4 |
| same file, new test `a_forward_scrub_from_a_scrub_stock_meets_the_next_checkpoint` | none | step 4 (below) | step 4 |
| same file, new test `the_time_of_one_scrub_map_on_a_large_grid` | none | `#[ignore = "instrument: .."]`, writes `scrub_map_cost_a.txt` | the map cost |
| same file, `the_two_stamp_routes_differ_on_a_ramp_on_a_bare_stock` | kept | kept (doc only) | brief |
| `tests/memory_budget_core_b1_b2_b3.rs` `the_simulation_estimate_is_the_held_result_formula` | `at_rest = E d + E d + G d + G m`, `scrub = 2 m + d`, `terms.checkpoint_stock == C E d` | `at_rest = E d + G d + G m`, `scrub = 2 m + 2 d + top`; the `checkpoint_stock` assert went | the term went; the scrub books two grids and the top list |
| same file, new test `the_bytes_per_cell_come_from_the_estimate_functions_a` | none | the table below, each value against the formula | brief |
| `tests/a_display_stride_degrades_before_a_refusal_d.rs` `estimate_of_today` | `2 E d + G d + G m + (2 m + d)` | `E d + G d + G m + (2 m + 2 d + top)` | the same formula move |
| same file, `a_degraded_run_cuts_as_the_full_run_and_states_its_stride` | `stock_bits(&cp.stock)` | `stock_bits(&cp.scrub_stock(&bbox))` | the field went |
| `tests/sim_prefix_memo_s5.rs` `fingerprint` | hashed `cp.stock` | hashes `mesh_frame.is_some()` and `stock_local_to_global.is_some()` (the scrub stock is a function of `mesh_stock`, which is hashed, and the request frames) | the field went |
| `tests/sim_prefix_memo_s5.rs` `the_snapshot_shares_checkpoints_rather_than_copying_them` | `held < checkpoint_bytes` with two grids per checkpoint | `checkpoint_bytes` counts one grid; the bound is `held < owned + checkpoint_bytes`, with `owned` = the samples (`size_of` + the 16 B `span_path` allowance of `estimated_bytes_with`) + the group grid | with one grid per checkpoint the old bound failed (`held 288769 B`, `checkpoint_bytes 203091 B`): the snapshot owns the sample stream, which now outweighs three grids. Injection (count each checkpoint grid in the estimate): red, `snapshot footprint 491836 B should stay under 288705 B owned plus the 203091 B` |
| `tests/stock_carries_across_setups_s0.rs` test 8 | twin lengths minus local lengths == twin minus carried, bit for bit | scrub lengths == local lengths == carried lengths, bit for bit | at a zero origin the scrub map is the identity |
| `tests/stock_changes_apply_to_the_stock_s3.rs` `the_playback_stock_receives_the_fill_through_the_group_map` | `cp.stock` | `cp.scrub_stock(&req.stock_bbox)`; the same ray values | the fill comes through the carry map now (the same rays) |
| `tests/lateral_scrub_playback_stock_g_lateralscrub.rs` `playback_route_removed` | `cp.stock` | `cp.scrub_stock(&stock_bbox())` | the field went |
| `tests/sim_identity_setup_playback_frame.rs` `final_playback_stock` | `&cp.stock` | `cp.scrub_stock(&stock_bbox())` (owned) | the field went |
| `tests/ramp_contained_in_region_g_rampcontain.rs` (`test-support`) | `checkpoint.stock` | `checkpoint.scrub_stock(&session.stock_bbox())` | the field went |
| `tests/union_coverage_m1.rs` (`test-support`, ignored evidence) | `last.stock` | `last.scrub_stock(&session.stock_bbox())` | compiles; not run (wanaka) |
| `compute/simulate.rs` unit tests `a_display_stride_changes_the_display_mesh_only`, `per_setup_multi_stock_simulation` | `cp.stock` | `cp.scrub_stock(&req.stock_bbox)` | the field went |
| `compute/sim_prefix.rs` unit test `snapshot_bytes_estimate_ignores_arc_shared_checkpoints` | literal with `stock` | literal without it | the field went |
| `rs_cam_viz/src/compute/worker/tests.rs` (three tests: the Top and Bottom pair, the two-setup flip, the lateral groove) | `checkpoints[i].stock` | `checkpoints[i].scrub_stock(&stock_bbox)` | the field went |
| `rs_cam_viz/src/controller/tests/session_keeps_only_what_it_reads_w2e.rs`, `.../the_gui_adopt_reads_the_rough_coverage_g_roughcov.rs` | literal with `stock` | literal without it | the field went |

No other value moved.

### The pinned values of the evidence test (step 3)

The digest is FNV-1a over the grid frame, every ray bit, every
`conservative_top` bit, the added flag and the slot table (`digest`, not
`machined`). Each pin is the `digest_mapped` of the step-1 table
(`~/.cache/rs_cam_simperf/a/step1_table.txt`, HEAD 1326a8d05). Before the
first edit I ran the step-1 test at HEAD a438167c5 (the twin still in the
tree, after W2.1 and W2.2); it printed the same 26 digests
(`~/.cache/rs_cam_simperf/a2/head_table.txt`).

| Fixture | Pins, in checkpoint order |
|---|---|
| `top_zero_origin` | `0x95ed558f150ca943`, `0xb6323d339490485a` |
| `top_odd_origin` | `0x4130801326f69a21`, `0x17949cec2fcf2a93` |
| `pair_whole_cells` | `0x95ed558f150ca943`, `0xb6323d339490485a`, `0x61884737430296fe`, `0x6df88c47db1ed928` |
| `pair_fractional_extent` | `0xbf27f57a0a3da227`, `0x514caf5b7446fc7a`, `0xe68da4496ada3438`, `0xba23ee131be5ce84` |
| `stock_changes_s3` | `0x1183c5bc81588ffd`, `0xcd75f95c36530976`, `0x936d40b4261e3d20` |
| `drill_top_and_bottom` | `0x53ac3d534cbc0beb`, `0xa5fca7da29ff4939`, `0x19f6447bee613e31`, `0xc45c6bff6f959dab` |
| `added_material` | `0x931fde08bf4bddf5`, `0xedd6649326e91185`, `0x22ca40ba59e9a49e`, `0x298ab9c334b6c838` |
| `lateral_between_z_groups` | `0x95ed558f150ca943`, lateral, lateral, `0x34a33970fcf05339`, `0x26f159e355f9fd5f` |

After the change every scrub stock has its pinned digest, and each scrub
stock equals the mapped stock in every ray, bound and `machined` flag.

Injection: `scrub_stock` returns a clone of `mesh_stock` for every
checkpoint (no map). Red:
`test result: FAILED. 1 passed; 2 failed; 1 ignored; ...`
(test 1 panics at the grid-origin assert of `compare`; test 2 lists 7
steps, for example `pair_whole_cells cp 2 -> 3 (Equal): cells_differ 326
max_abs_mm 1e0 top_cells 119`). Restored from
`~/.cache/rs_cam_simperf/a2/simulate.rs.good`, `cmp` clean.

### Step 4: the forward replay after a scrub reset

How the viewer resumes (`rs_cam_viz/src/app/simulation.rs`):

1. The reset puts `cp.scrub_stock(..)` in `playback.live_stock` and sets
   `live_sim_move = boundaries[cp_idx].end_move`.
2. The forward loop skips each entry with `tp_end <= current_live`. The
   next entry gets `local_start = 0` and calls
   `simulate_toolpath_range(toolpath, tool, direction, 0, local_end)` (a
   drill entry: `apply_drill_op`).
3. `replay_moves` starts the record when `first_move <= 1 ||
   grid.toolpath_cells.len() != grid.cell_count()`
   (`dexel_stock/simulation.rs:166`, after W2.2). Both hold here.
4. The scrub stock carries no record: a mapped stock comes from
   `TriDexelStock::from_bounds` (`stock_carry.rs:165`; then
   `dexel_stock/mod.rs:156` -> `DexelGrid::z_grid_from_bounds` ->
   `DexelGrid::from_bounds`, `stock/dexel.rs:917`, which sets
   `toolpath_cells: Vec::new()`). A lateral clone goes through the
   hand-written `impl Clone for DexelGrid` (`fn clone`,
   `stock/dexel.rs:845`), which sets `toolpath_cells: Vec::new()`. The twin of HEAD
   was a clone too, so it carried no record either. No record crosses a
   boundary in either design.

The test `a_forward_scrub_from_a_scrub_stock_meets_the_next_checkpoint`
mirrors that loop: for every pair of consecutive checkpoints of one Z-axis
group it takes `scrub_stock` of the first, maps the next entry with
`group_toolpath_to_global` / `group_drill_op_to_global` (the helpers of
`build_playback_data`), stamps it with `simulate_toolpath_range(.., 0, n)`
at the group's `cut_direction()` (or `apply_drill_op`), and compares the
result with `scrub_stock` of the second. The viz unit test of
`app/simulation.rs` drives only `carried_group_start_stock`, not the
reset; so the core test mirrors the loop and does not run the viz code.

Result (12 steps over the 8 fixtures; table
`~/.cache/rs_cam_simperf/a2/the_scrub_stock_a_replay.txt`):

| Class | Steps | Measured |
|---|---|---|
| **Equal bits** (rays, `conservative_top`, `machined`) | 7: `drill_top_and_bottom` 0->1 (Top, drill then pocket) and 2->3 (Bottom, twist drill then spot); `added_material` 0->1 (Top, through added material) and 2->3 (Bottom); `stock_changes_s3` 1->2 (Bottom); `pair_whole_cells` 2->3 (Bottom); `lateral_between_z_groups` 3->4 (Bottom) | 0 cells differ, 0 bounds differ, 0 flags differ |
| **Route** (the known difference on the sloped move) | 4: the ramp step 0->1 of `top_zero_origin`, `pair_whole_cells`, `pair_fractional_extent` (18 cells, max 1.103e-2 mm), `top_odd_origin` (40 cells, max 6.031e-3 mm) | the replay (playback route) leaves `conservative_top` higher and `machined` false on 515 cells (512 at the odd origin); these are the step-1 numbers with the sides swapped. Row envelope: 0 cells outside it with the playback stock as the first argument of `compare`, as in step 1 (the HEAD table also shows `outside_row_envelope 0`). With the arguments the other way, 1 cell is outside it, because the check reads its second stock against the neighbours in its first. The test asserts 0 in the step-1 order |
| **Nearest node** (flip over a fractional extent) | 1: `pair_fractional_extent` 2->3 | 48 cells, 0.5 mm (one cell), every one inside the one-row envelope; bounds and flags equal |

So on a level, plunge or drill step the replay from a scrub stock gives the
next scrub stock bit for bit, in a Top group and in a flipped Bottom group
at a whole number of cells. The step-4 stop rule does not fire. I expected
`f32` rounding on the Bottom steps; the measurement shows equal bits, so
the test asserts `Equal` there.

### The map cost

`scrub_stock` maps a whole grid at each scrub reset (and at each MCP
composite export). The instrument (ignored test, 3999 x 3999 = 15 992 001
cells, a fresh stock, `scrub_map_cost_a*.txt`):

| Build | Checkpoint | `clone` (the reset of HEAD) | `scrub_stock` |
|---|---|---|---|
| test profile (opt-level 0) | identity | 0.056 s | 2.523 s |
| test profile (opt-level 0) | Bottom (flip) | 0.055 s | 4.612 s |
| `--release` | identity | 0.061 s | 0.331 s |
| `--release` | Bottom (flip) | 0.055 s | 0.507 s |

The viz calls it **on the UI thread**: the scrub reset runs inside the
frame update (`app/simulation.rs`, the per-frame live-sim step), as the
clone of HEAD did. A backward scrub on a 16 M cell grid now holds the frame
for about 0.3 s (Top) to 0.5 s (Bottom) in a release build, against about
0.06 s for the clone of HEAD. A fresh stock is the cheapest case: a ray of
two or more segments goes through the overflow pool, so a cut stock can
cost more. The MCP export runs on the UI thread too.

### Budget

`budget/estimate.rs` now books, per grid cell:

`E x dexel (prior) + G x dexel (tail) + G x mesh (composite)
 + mesh + full mesh + 2 x dexel + top (scrub)`

- `checkpoint_stock` (`E x dexel`) went.
- The scrub term books two grids, not one. Count of grids that live at
  once after A: a scrub reset builds the scrub stock while
  `playback.live_stock` still holds the old grid (the old one drops on the
  assignment); the MCP composite export builds a scrub stock beside the
  live stock. The reset of HEAD had the same overlap (a clone beside the
  live stock), and the estimate of HEAD booked one grid; this patch books
  both.
- `top` = `scrub_top_list_bytes()` = `size_of::<f32>()`: the list of ray
  tops that `recompute_conservative_top` builds when the map flips (a
  Bottom checkpoint). It lives during the map.
- Every size stays a `size_of`; the new function cites its source.

Bytes per cell by `SimulationLoad::estimate_at_stride(4000, 4000, k)` with
no moves and no trace (test
`the_bytes_per_cell_come_from_the_estimate_functions_a`; `dexel` = 17,
`mesh` = 98, `top` = 4; "before" is the same test at HEAD before the edit):

| E | G | stride | before | after |
|---|---|---|---|---|
| 4 | 1 | 1 | 464 | 417 |
| 4 | 1 | 2 | 317 | 270 |
| 4 | 1 | 4 | 280.25 | 233.25 |
| 9 | 1 | 1 | 634 | 502 |
| 9 | 1 | 2 | 487 | 355 |
| 9 | 1 | 4 | 450.25 | 318.25 |

`SimulationLoad::bytes_per_cell` (stride 1): E = 4: 464 -> 417; E = 9:
634 -> 502. The saving is `E x 17 - (17 + 4)` B per cell.

Injection: the scrub term with one grid. Red:
`memory_budget_core_b1_b2_b3`: `test result: FAILED. 13 passed; 2 failed;
...`; `a_display_stride_degrades_before_a_refusal_d`: `test result: FAILED.
2 passed; 1 failed; ...`. Restored, `cmp` clean.

### Test results

Every cargo call ran as `CARGO_LANE_SLOTS=1 timeout <=900 scripts/cargo_lane.sh .. -j 4` (viz `-j 2`), one at a time. `df -h /`: 48 GB to 49 GB free throughout.

Named sentries (`~/.cache/rs_cam_simperf/a2/sentries.sh`; the last three with `--features test-support`):

```
the_scrub_stock_is_the_mapped_local_stock_a: test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.43s
sim_prefix_memo_s5: test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.74s
checkpoint_mesh_ab_m2: test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
checkpoint_mesh_on_demand_m2: test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
lateral_scrub_playback_stock_g_lateralscrub: test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
sim_identity_setup_playback_frame: test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
stock_carries_across_setups_s0: test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
stock_changes_apply_to_the_stock_s3: test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
sim_peak_memory_g_simmem: test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.27s
a_rerun_releases_the_old_simulation_g_simmem: test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
memory_budget_core_b1_b2_b3: test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
a_display_stride_degrades_before_a_refusal_d: test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
retract_intent_move_type_census_w6: test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.97s
union_coverage_m1: test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
ramp_contained_in_region_g_rampcontain: test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.91s
```

(`sim_prefix_memo_s5` first ran red, `20 passed; 1 failed` in `the_snapshot_shares_checkpoints_rather_than_copying_them`; the bound change is in the table above; the line is the rerun.) `checkpoint_mesh_ab_m2` and `union_coverage_m1` hold only ignored evidence runs. Instrument runs: `-- --ignored the_time_of_one_scrub_map`: `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 7.53s` (test profile) and `finished in 1.12s` (`--release`).

Bit nets (`~/.cache/rs_cam_simperf/nets.sh ~/.cache/rs_cam_simperf/a2/nets`), every one exit 0:

```
a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope: test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.58s
a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope: test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s
a_partly_covered_cell_is_cut_once_per_toolpath_g_simscan: test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.30s
the_simulation_meets_the_swept_volume_g_simscan: test result: ok. 0 passed; 0 failed; 9 ignored; 0 measured; 0 filtered out; finished in 0.00s
swept_stamping_s1: test result: ok. 9 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 2.78s
band_stamping_determinism_s3: test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.47s
sub_cell_stamping_fa: test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
dexel_stock_z_frame_f024: test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.06s
playback_band_dispatch_s6: test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.08s
sim_trace_sample_rate_g_simmem: test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.97s
stock_changes_apply_to_the_stock_s3: test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
a_helix_inside_the_core_leaves_a_post_g_simcore: test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s
a_split_descent_strikes_like_one_move_g_simcore: test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.44s
rest_stock_identity_g_restres: test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
sim_prefix_memo_s5: test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.72s
lib the_six_cell_loops: test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2973 filtered out; finished in 0.47s
```

Core `--lib`: `test result: FAILED. 2951 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 156.45s`. The 8 reds are exactly the known set: the four `planner_sim_dexel_parity_*` (`contour_parallel`, `contour_parallel_world_stock_declared`, `geodesic_adaptive`, `geodesic_adaptive_world_stock_declared`), `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44`, `a_fresh_level_cuts_the_band_of_a_sweep_region_p43`, `compute::simulate::tests::column_deviations_pointwise_against_flat_model`, `feeds::envelope::tests::the_envelope_meets_its_time_budget`.

Viz `--lib`: the first run hung at 717/718 with only `with_no_settings_the_budget_is_half_of_the_system_memory` open, and the 600 s timeout ended it (no `test result:` line). Rerun with `--skip`: `test result: ok. 715 passed; 0 failed; 2 ignored; 0 measured; 1 filtered out; finished in 59.71s`. That test alone (`--exact`): `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 717 filtered out; finished in 0.00s`. The viz files I edited are all `--lib` modules (worker tests, controller tests); I edited no viz integration test.

`rs_cam_cli`: exit 0; `test result: ok. 88 passed; 0 failed; ...` plus 21 more binaries, each `ok` (4, 2, 2, 1, 1, 3, 2, 9, 2, 1, 1, 1, 1, 1, 1, 2, 1, 1, 2 passed, 0 failed); log `~/.cache/rs_cam_simperf/a2/logs/rs_cam_cli.log`.
`rs_cam_mcp`: `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.26s` and `test result: ok. 0 passed; ...` (doc tests).

`rustfmt --edition 2024 --check`: clean on all 21 changed files.
Clippy (`--workspace --all-targets --features rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -- -D warnings`): `Finished`, exit 0, no warning.

### Open points

1. **The map on the UI thread** (above): 0.3 s to 0.5 s per backward scrub
   at 16 M cells in release, against 0.06 s for the clone of HEAD. A worker
   build of the scrub stock, or a cache of the last scrub stock per
   checkpoint, would remove the hitch; both are out of the scope of this
   patch.
2. **The live box.** The viz readers pass `session().stock_bbox()`, the
   live stock box, as `carried_group_start_stock` already did. The view
   keeps its checkpoints after an edit. After a stock edit on stale results
   the map now uses the new box; the twin of HEAD did not depend on it.
3. **The route difference** (accepted for this patch, operator ruling
   open): on a sloped move the scrub stock is now the metric-route stock.
   After a scrub reset the forward replay stamps with the playback route,
   so a forward scrub from a reset and the next reset disagree on the ramp
   cells by the same 18 cells and 515 bounds. Before A the reset and the
   replay used one route, and the checkpoint mesh used the other.
4. **Comments that still name the twin**, in files outside my list:
   `dexel_stock/mod.rs`, `dexel_stock/simulation.rs`,
   `dexel_stock/playback.rs`, `benches/hot_paths.rs:249`,
   `tests/playback_band_dispatch_s6.rs`,
   `tests/a_sloped_move_cuts_to_its_swept_envelope_g_sweptslope.rs:64`,
   `tests/retract_intent_move_type_census_w6.rs:22`, and the old line
   numbers in the docs of `SimulationEstimate` (`budget/estimate.rs`).
   `dexel_stock/CLAUDE.md` says "only the playback stock keeps one (the
   scrub)": still true of the viewer's live stock. No folder `CLAUDE.md`
   names `SimCheckpointMesh::stock` or `global_stock`, so I changed none.
5. `TriDexelStock::checkpoint` and `simulate_toolpath_with_lut_cancel` lost
   their production caller in `compute/simulate.rs`. Both keep callers
   (`dexel_stock/mod.rs` tests; `simulate_toolpath`, `stamping.rs` and
   `adaptive3d` tests), so clippy shows no dead code.
6. The benchmark identity (`compare_runs.py`), the peak RSS before and after
   and the timing pair belong to the lead.

Note added after review: the route classes of the step-4 test now also
assert the row envelope with the playback stock first (0 cells outside, as
in step 1). The rerun gave `test result: ok. 3 passed; 0 failed; 1 ignored;
0 measured; 0 filtered out; finished in 0.47s`, and clippy on `rs_cam_core
--all-targets` with the three features gave `Finished`, no warning.

## Lead gates and operator ruling (2026-12-10)

- The operator ruled on 2026-12-10: commit item A. The operator accepts the
  route difference of the scrub stock on a sloped move (up to 0.011 mm on
  the test ramp) and the pause of 0.3 to 0.5 s at a backward scrub on a
  grid of 16 M cells. Follow-up item: move the map off the UI thread.
- Job identity (6.2): `IDENTICAL` against `base_e2089b491`, four runs.
- Timing: `simulate_s` 30.5 to 21.5 and 21.8; wall 1:20 to 1:10.4 and 1:11.5.
- Peak RSS: 1.34 GB to 1.21 GB.
- Nets of 6.1 and FM1: green. G-OPGOLDEN: red, equal to the log of HEAD.
  `rs_cam_core --lib`: 2951 passed, the same 8 red. `rs_cam_viz --lib`
  (716 passed), `rs_cam_mcp`, format, the full lint: green.
