# Design 36: the ring order of a Scallop finish

Marks: [C] read in the code, [M] measured, [I] inferred. HEAD is `7bf45cb55`.
Core paths start at `crates/rs_cam_core/`.

## 1. Recommendation

1. The defect is real, and it has one cause: the order step measures a closed ring at 16 points only.
2. Measure a closed ring at each of its vertices. Keep the rule "nearest ring next". Add no cost function.
3. On the real R1 Scallop, the closing length goes from 27.7 % to 1.1 % (73.0 m to 2.8 m of 262.9 m) [M, replay].
4. The link time model goes from 528.7 s to 490.5 s. The R2 Scallop does not change [M, replay].
5. A time cost and a neighbour preference give no useful gain on top. Do not build them.

"Closing length" is the cut length whose nearest line on each side is already cut.

## 2. The decided design

All code is in `src/finish/surface_link.rs`. No public signature changes.

**One owner for "where can a loop start".** Add one private function:

```rust
/// The distinct moves of a closed loop that can start at any of its vertices.
/// `None`: the loop keeps its stored start.
fn rotatable_cycle(
    moves: &[(usize, crate::toolpath::Move)],
) -> Option<&[(usize, crate::toolpath::Move)]>
```

- It holds the three guards that `rotate_closed_loop` has now: at least four
  moves, `Linear` moves only, and a last target equal to the first within
  `LOOP_CLOSE_EPS_MM`. It returns `moves[..len - 1]`.
- `rotate_closed_loop` calls it and drops its own copy of the guards. The search
  for the nearest vertex, the direction and the provenance stay the same.
- The order step calls it for a `FragmentKind::ClosedLoop`:
  - `Some(cycle)`: push each point of `cycle` to the picker.
  - `None`: push the entry point only, because that ring starts there.
- An `OpenRun` pushes its entry point only, as now.

**Delete** `LOOP_SEED_POINTS` and `loop_seed_points`. Leave no switch.

Result: the picker and the rotation read the same points. The distance that
selects a ring is then the distance of the real hop.

**Do not change** `geometry/nn_order.rs`, `dressup/tsp.rs`, the link ladder,
`RelinkParams`, `RelinkReport` or `finish/scallop/research.rs`.

## 3. Edit list

Each stage can land alone. Stage 1 is the complete repair.

**Stage 1: the rule**

1. Write the sentry of section 4. Gate: arms a and b are red on HEAD, arm c is green.
2. Add `rotatable_cycle` and call it in `rotate_closed_loop`.
   Gate: `link_stage_g_linkstage` is green. The output does not change in this step.
3. Call it in the order step. Delete the constant and the function.
   Gate: the sentry is green; `link_stage_g_linkstage`,
   `scallop_intra_pass_relink_am7`, `scallop_trace_survives_relink_g_linktrace`
   and `nn_order_scaling_g5_g6` are green.
4. Correct the comment in the order step ("decimated, deterministic sample").
5. Run the sentries of section 6.
6. Run `every_op_keeps_its_toolpath_g_opgolden`. Only these arms can move:
   `scallop/fresh`, `scallop/rest`, `scallop/regions`, `scallop/regions_rest`.
   Bless with `RS_CAM_BLESS_OPGOLDEN_ARMS` for the arms that moved. Add a line
   to the bless log in that file.
7. Name the sentry in `src/finish/CLAUDE.md`. That file has 3999 characters and
   the limit is 4000. Shorten a line first.
8. Gate: core `--lib`, viz `--lib`, mcp, then clippy.

**Stage 2: the proof on real jobs** (no code)

1. Build the CLI before and after stage 1.
2. Run `nz_wanaka_wide_r1.toml` and `nz_wanaka_wide_r3_r1_auto.toml`
   (`planning/fixtures/nz_wanaka_wide/`). Their R1 Scallops use the contour path.
3. Run `rivmap100.toml` as the control. Its Scallop has `iso_field = true`, so
   its G-code must be byte-identical.
4. Run a copy of the full program (the command is in the lead's `run.sh`).
5. Report before and after for each Scallop: closing length, hops, retracts,
   operation time, and the scallop height or deviation of the simulation.

| Value | Accept |
|---|---|
| Closing length, R1 Scallop of the full program | at most 2.4 % (section E5: the worst chain order) |
| Closing length, each other Scallop | not higher than before |
| Operation time, each Scallop | not higher than before |
| Scallop height and collisions | not worse than before |
| Fed positions of the rings | the same set, except link moves |
| rivmap100 | identical G-code |

The measure scripts are `extract.py`, `nb.py` and `replay.py` in
`~/.cache/rs_cam_lead_scratch_2026-12/design36/`. The lead copies them into the
campaign folder before the "before" run.

## 4. The sentry

File: `tests/a_scallop_takes_the_next_ring_g_ringorder.rs`. It calls
`relink_fragments_with_kinds` on a flat mesh, as `link_stage_g_linkstage` does.
Use `reorder: true` and `hookup_distance: 0.0`. Read the ring order from the
radius of the fed moves.

| Arm | Fixture | Assert | HEAD |
|---|---|---|---|
| a | 24 nested rings, radius 20 mm down, pitch 0.5 mm, 240 vertices; ring k starts 8k vertices round | visit order is 0, 1, 2, ... 23 | order 0, 2, 4, ...; 11 closing rings [M, model] |
| b | the same radii, 480 vertices; an outer family goes in and a hole family goes out, emitted in turn; ring k starts 15k vertices round | radii fall monotonically | 4 closing rings [M, model] |
| c | run 0 exits at the origin; open run 1 is (30, 1), (1, 1), (-30, 1); closed ring 2 has its centre at (8, 0) and radius 3 mm | visit order is 0, 2, 1 | green [I] |

The numbers 8 and 15 are half of the HEAD sample stride (16 and 31 vertices).
They put the next ring farthest from its samples. Arm a must also assert that
the pass has 24 fragments, so that an empty pass cannot be green. Arm a must
assert that each hop from ring to ring is 0.5 mm long (the pitch) within 1e-6 mm.

Injections. Each one must go red:

1. Push each 16th vertex only: arm a.
2. Push the entry point only: arms a and b.
3. Push all points of an `OpenRun`: arm c.
4. Rotate to the vertex after the nearest one: the gap assert of arm a. The
   order stays correct and the gap becomes 0.55 to 0.72 mm [M, model].

## 5. Stop rules

- Stop if an arm of the golden file moves that step 6 does not name.
- Stop if rivmap100 changes, or if a caller without kinds changes.
- Stop if the operation time of a Scallop increases. Report the numbers.
- Stop if a link, burial or collision sentry goes red. Do not edit that sentry.
- Do not add a time cost, a neighbour rule or a new parameter in this row.
- Do not change the lift or the plunge of a hop in this row.

## 6. What must stay the same

| Property | Guard |
|---|---|
| Cut positions and climb or conventional direction | `link_stage_g_linkstage` arm c; `scallop_intra_pass_relink_am7` |
| Ring entry at the nearest vertex | `link_stage_g_linkstage` arm d |
| No kinds gives identical output | `link_stage_g_linkstage` arm f |
| Links clear standing stock | `a_link_between_regions_clears_standing_stock_b16`, `a_link_reads_the_live_stock_g_livelink` |
| A lifted link lands as an entry | `a_lifted_link_lands_as_an_entry_b20`, `a_lifted_link_slopes_from_its_ends_g_livelink` |
| The boundary clip | `a_lifted_link_survives_the_boundary_clip_g_livelink` |
| Feeds follow the surface | `a_scallop_ring_connector_rides_the_surface_g_tierburial`, `fed_chords_ride_the_surface_g_tierburial` |
| Iso field path | `a_scallop_iso_field_link_clears_standing_stock_d1`, `scallop_is_the_same_in_parallel_perf3` |
| Depth steps and their order | `a_finish_through_thick_stock_takes_depth_steps_g_maxdepth`, `a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth` |
| Ring trace after the relink | `scallop_trace_survives_relink_g_linktrace` |
| Picker order at the other sites | `nn_order::tests`, `nn_order_scaling_g5_g6` |

The depth-step pass calls the relink with `reorder = false` and no kinds
(`session/compute/max_depth.rs`) [C]. It reads the finished ring path, so its
input order can change. Its own rule does not change [I].

## Evidence (for the lead)

Source program: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/30/full/AC/`.
Tier 1 is the R1 Scallop (21 regions, 1204 fragments, 262.9 m). Tier 0 is the
R2 Scallop (343 rings, 285.4 m). I extract the real rings from `all.nc` and
replay the greedy walk in Python. The replay is not the Rust code. Stage 2 gives
the real numbers.

The link time is a model: rest to rest on each leg, with the acceleration, feed
and plunge of the job, and one lift of 0.63 mm (the measured median). Use it to
compare orders, not as an absolute time.

### E1. Is the 16-point seed the only cause?

Yes, for all material length. Instrument check: my score of the emitted tier 1
is 27.7 %; the lead's `classify2.py` gives 27.5 %.

| Tier 1 order | Closing | Hop travel | Retracts | Link time |
|---|---|---|---|---|
| emitted | 27.7 % | 4.40 m | 13 | 528.7 s |
| 16 points, three random phases | 30.0 to 30.9 % | 4.48 to 4.85 m | 13 to 16 | 540 to 550 s |
| 64 points | 24.6 % | 4.13 m | 17 | 516.3 s |
| 256 points | 21.7 % | 3.93 m | 14 | 498.0 s |
| one point each 5 mm | 24.3 % | 4.34 m | 16 | 517.8 s |
| one point each 2 mm | 13.2 % | 3.96 m | 15 | 500.3 s |
| one point each 1 mm | 1.1 % | 3.80 m | 18 | 496.8 s |
| **all vertices** | **1.1 %** | **3.80 m** | **14** | **490.5 s** |

- The points of a ring stand 60 to 90 mm apart on the long rings. The rings
  stand 0.3 to 0.45 mm apart. The nearest point is then often on a ring that is
  many rings away. `rotate_closed_loop` enters that ring at its true nearest
  vertex, and the walk leaves uncut rings behind.
- Derivation: with ring spacing d and point spacing s, the ring at 2d can win
  when sqrt(d² + (s/2)²) >= 2d. Thus s must be less than 2·sqrt(3)·d, or 3.46 d.
  That is 1.0 to 1.6 mm here, which agrees with the table.
- A larger fixed count is not a repair. It fails again on a longer ring.
- Regions, islands and open fragments (14 of 1204) are present in the replay.
  They leave 1.1 % at most.
- Tier 0 is good by luck. Its rings all start at the same corner. With random
  ring starts, the same rule gives 33 to 35.5 % on tier 0. With all vertices it
  gives 0.0 % and the order of today.

### E2. The three rules

| Rule | Tier 1 closing | Link time | Retracts | Tier 0 closing | Tier 0 link time |
|---|---|---|---|---|---|
| (a) all vertices, XY distance | 1.1 % | 490.5 s | 14 | 0.0 % | 122.0 s |
| (b) all vertices, hop and plunge time | 5.6 % | 488.9 s | 15 | 7.4 % | 125.8 s |
| (a) + a ring beside cut ground first | 1.1 % | 490.5 s | 14 | 0.0 % | 122.0 s |
| (c) = (b) + a ring beside cut ground first | 1.2 % | 487.9 s | 15 | 0.0 % | 122.0 s |

- Cost of (b), in seconds: lift / 1500 mm/min + gap / 3657 mm/min + descent /
  240 mm/min, with acceleration legs. The rates come from the job and the machine.
- (b) makes strips again. At 240 mm/min, a descent of 0.1 mm costs the same time
  as 1.5 mm of feed at 3657 mm/min. On a slope, the rule then skips rings to
  save descent. On tier 0 it is also slower.
- (c) saves 2.6 s against (a) on tier 1. A change of the first ring alone moves
  (a) between 487.0 s and 499.0 s (8 starts). The gain is inside that spread.
- With (a), the preference for a ring beside cut ground changes nothing. The
  nearest ring already is that ring.
- A cost change inside the kernel also moves each caller with `reorder: true`.
  Rule (a) moves the contour Scallop only.

### E3. The user's question about plunges

The user is correct that plunges cost time. The order cannot remove them.

- Real hops at nominal feeds: tier 1 has 1203 links and 349.6 s; tier 0 has 342
  links and 147.9 s [M].
- A tier 1 hop of 0 to 1 mm costs 0.252 s on average. Almost all of that is lift
  and plunge. For 1203 hops, that floor is about 300 s.
- With one lift of 0.63 mm for each hop, the nominal time goes from 334.5 s to
  302.2 s under (a). So (a) already takes almost all that an order can give.
- 1167 of the 1190 tier 1 links are lifted; 23 stay at depth (`AC/log.txt`) [M].
  To save the remaining time, the tool must step to the next ring at depth. That
  changes a link safety rule, so it needs its own row and design.

### E4. Where do two fronts close?

Under (a), tier 1 keeps 2.79 m of closing length:

- 0.67 m is on rings that close along more than half of their length. These are
  the last rings of a front that shrinks to a point. The largest is 85 mm long;
  the median is 15 mm.
- 2.12 m is on parts of other rings, where two fronts touch. No ring has more
  than 48 mm of closing length. On HEAD, one ring has 2366 mm.
- 58 % of the 2.79 m has a neighbour line of another region.

What an order can avoid: a long strip between two cut areas. An island does not
force one. The walk goes in from the outer edge, crosses the meeting line, and
goes out to the island (arm b of the sentry).

What an order cannot avoid:

- the last small ring at the centre of each closed front;
- the short contact where two hills or two regions meet, because each ring there
  touches cut ground on two sides.

It is not proved that the strips break in the real cut. `QUEUE.md` says the same.

### E5. The later `tsp` step

- A discrete Scallop allows a global rapid reorder and forbids link moves
  (`compute/catalog/tests.rs`,
  `scallop_config_transform_capabilities_dispatch_splits_reorder_from_links`) [C].
  So `tsp` can run after the relink.
- It moves complete chains between full retracts. It cannot move a ring inside a
  chain [C]. Under (a), tier 1 has 15 chains and tier 0 has one.
- Nearest-first on these chains gives the same order (1.06 %). Of 40 random
  chain orders, the worst gives 2.41 % [M, replay]. `tsp` needs no change.

### E6. Who moves

Only a caller that passes fragment kinds can move. That is the staged contour
Scallop (`finish/scallop/research.rs`, `RingLink::Stage`) [C].

| Caller | Order step | Moves? |
|---|---|---|
| Contour Scallop, separate rings | on, with kinds | yes |
| Iso field Scallop (`RingLink::RingOrder`) | off, no kinds | no |
| Continuous Scallop | no relink | no |
| Steep and Shallow, Unified Finish, project curve | on, no kinds | no |
| Drop Cutter, Waterline (`compute/execute/shared.rs`) | no kinds | no |
| Depth-step extra cuts (`session/compute/max_depth.rs`) | off, no kinds | rule no, input yes |

Correction to the brief: the `rivmap100.toml` and `rivmap100_tiered_finish.toml`
Scallops have `iso_field = true`. They are a control, not a proof. In
`nz_wanaka_wide_r3_r1_auto.toml`, the R3.2 Scallop is iso field and the R1.0
Scallop is contour.

Pinned values: the four golden arms of step 6. The arms `scallop/iso_field`,
`scallop/iso_field_rest` and `scallop/continuous_flipped` must not move. I found
no other stored hash of a contour Scallop with `rg`; the test run confirms it.

### E7. Search cost

| | Tier 1 | Tier 0 |
|---|---|---|
| Points in the picker | 793 209 | 512 725 |
| Queries | 1203 | 342 |
| Points read by all queries (emulated grid) | 893 055 | 15 746 |
| Worst query | 125 333 | 68 |
| Points indexed in all builds | 987 338 | 761 346 |

- The work is about two reads for each vertex. `rotate_closed_loop` already
  reads each vertex once. Thus the order step stays linear in practice.
- The tier 1 relink takes about 6 s now, by the log times. I expect no visible
  change [I].
- Memory: a picker point is two `f64` and one `u32`, 24 bytes with padding. That
  is about 19 MB for tier 1, plus the grid index. The relink frees it at its end.
- The worst case is a far jump over many cut rings: one query then reads many
  dead points. The picker builds its index again when half of the rings are gone,
  and that limits the cost.
- Other sites push the same points as before, so their order and cost stay.

### E8. Decisions for the lead

1. Accept rule (a) alone and close parts (2) and (3) of row 36 with this evidence.
2. Open a new row for the at-depth step to the next ring, or leave it. The limit
   of the gain is about 300 s on tier 1 and 148 s on tier 0, at nominal feeds.

## Lead rulings, 2026-12-27

1. **Rule (a) is accepted alone.** No time cost and no neighbour rule (parts 2 and 3 of row 36 are closed).
2. The lead repeated E1 with a separate walk and with `classify2.py`. R1 Scallop: 27.4 % emitted, 29.1 % with
   16 points and random starts, 1.3 % with all vertices (the same from random starts). R2 Scallop: 0.0 % with all
   vertices, 32.9 % with 16 points and random starts. Ring to ring travel on R1: 4.40 m to 3.80 m.
3. Those numbers are a replay of the rings in Python. Stage 2 must show them in the G-code of the real code.
4. The step to the next ring at depth is row 40 of `QUEUE.md`. It is not part of this row.
5. The implementer starts when `adaptive3d/clearing.rs` is free. One agent changes code at a time.
6. **Operator, 2026-12-27 ("yes to boath"):** the 2.6 s on the R1 Scallop of the full program are accepted. In the real code
   the closing length goes from 27.5 to 1.7 %. The gain of 38 s in the model does not show in the real code.
