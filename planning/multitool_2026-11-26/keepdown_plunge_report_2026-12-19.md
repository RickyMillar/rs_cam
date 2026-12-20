# Keep-down plunge of the 18 mm non-centre-cutting rough (2026-12-19)

Status: the lead ruling "option 2, then option 1" is built. All gates are
green except the pre-existing reds, which are the same as at HEAD. On the
real job, the front reproduction has 0 non-centre findings. TP20 runs
within about 1 s of HEAD, and the job leaves about 345 mm² as
`NoCoreEntry`. Nothing is committed.

## Cause (unchanged from the first stage)

- TP20 'Front bulk rough 18 mm', move 13526 (X309.275 Y260.090 Z18.394,
  2.356 mm of wood). The keep-down link is NOT the cause.
- The ramp emitter (`dressup::entry_descent::emit_ramp`, core branch) calls
  `replan_descent_at_limit`. All 8 directions fail: the entry is at the
  bottom of a bowl of the model, and in each direction the floor rises
  faster than the core ramp slope (3 deg). `emit_ramp` then feeds a
  straight `EntryPlunge` and returns the G-CENTRECUT refusal.

## What I built

All in `crates/rs_cam_core/src/adaptive3d/clearing.rs` unless stated.

Kept from option 3:
- `planner_entry_frame` (line 1035): the one planner `EntryFrame`.
- `plan_entry` (line 1087) returns `Option`. It calls `core_entry_refused`
  (line 1270), which runs the style emitter of the entry
  (`emit_style_entry`, line 1210: `path::emit_bore_helix` or
  `entry_ramp::emit`) into a scratch toolpath. A refusal gives `None`. A
  centre-cutting tool returns `false` at the first line (`core_of` is
  `None`), so its plan stays bit for bit.
- `leave_no_core_entry_parts` (line 1731, now `pub(super)` for its lib
  test): a lower level leaves the part of its region under a higher
  `NoCoreEntry` outline, with the same reason.

New (option 2, then option 1):
1. A refused FIRST entry of an outline plan (`plan_and_emit_region`,
   line 4253). `refused_first_entry` (line 3320) reads the first `Rapid`
   of the 2D plan through `entry_refused` (line 3341: the routed keep-down
   entry first, then `plan_entry`; the same read as
   `LevelSink::commit_pending`). On a refusal the plan does not go out:
   `OutlineRecords` (line 3279) restores the records of that plan, and the
   bore region is cut back. The bowl (`entry_bowl`, line 3387: a disc of
   the tool radius round the seed, with sides from the cut tolerance) is
   left as `NoCoreEntry`. The outline without the bowl goes back to the
   front of the outline queue, and the planner seeds it again: the 2D
   planner takes its next-best entry (the distance-transform maximum of
   what is left). `ENTRY_RETRY_CAP` (line 3275, 8) caps the new plans per
   region; past the cap the outline is left.
2. A refused LATER entry (a re-entry or a sweep entry, the real-job case).
   `stamp_and_advance` (line 1917) logs
   "G-CENTRECUT entry refused: no core-legal descent" and sets
   `PlannerCursor::core_blocked` (line 783). The next cut goes to
   `LevelSink::reenter_cut` (line 2965) from `emit_clipped` (line 2944).
   It moves the entry along the cut to the first point that admits a
   core-legal descent, emits a `Rapid` there and the rest of the cut. The
   skipped prefix (its XY box grown by the tool radius, `skipped_box`,
   line 3368) goes to `core_skipped` (line 2924). The region loop records
   each such box as `NoCoreEntry` (line 5064). With no legal point the
   whole cut is skipped and the block holds to the next entry.
3. Removed from option 3: `hold_core_block`, `core_refusals`, the
   whole-region leave in the region loop, and the `drops` test on the
   route branches. A refusal no longer blocks the rest of the region.

`crates/rs_cam_core/src/adaptive3d/left_stock.rs`: `LeftWhy::NoCoreEntry`
and `PlaceWhy::NoCoreEntry`. The place rule changed: a place takes
`NoCoreEntry` when ANY of its cells holds a `NoCoreEntry` record (option 3:
when it held the most). The reason: the ring round a bowl loses its
centre, so it can have no field, and `NoField` cells outnumber the bowl
cells. The other reasons there follow from the bowl.

`crates/rs_cam_core/src/compute/toolpath_stats.rs` (OUTSIDE the brief, one
match arm; the summary must show the reason): "the tool does not cut at
its centre, and no ramp or helix entry takes its core to the level floor
there".

## Where the code differs from the ruling

- Ruling item 1 asks for "the next-best points the entry picker would
  take". For a first entry I remove the bowl disc from the outline and let
  the 2D planner seed again. It then picks the distance-transform maximum
  of the rest. I do not pass a candidate list into `adaptive/` (not
  owned).
- For a later entry, the "other candidate" is the next point along the
  same cut. The ruling item 2 fallback applies: the region cut proceeds
  from the new entry. Behaviour: the skipped prefix leaves stock, and a
  later pass beside it can engage more than the plan says. The real job
  shows no new finding and no collision.
- Each refusal records "part of a region" cheaply: the bowl disc or the
  prefix box, not the region.
- The other passes (waterline cleanup, wall pass, strip pass, region
  contour) use the same `core_blocked` / `reenter_cut` path.

## Sentries

In `crates/rs_cam_core/tests/a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut.rs`:
- `the_pit_rough_never_plunges_its_core_into_wood` (kept, doc updated):
  cone pit, 0 core strikes, no plunge finding, no CentreCut export
  warning, a `NoCoreEntry` place over the pit.
- NEW `a_refusing_bowl_leaves_only_the_bowl_and_the_flat_is_cut`: ONE
  region with a bowl (cone round (-30, 0), slope 0.2, bottom Z 2) and a
  flat floor at Z 2 for `x > 10`, stock 120 mm square. The bowl is the
  widest part, so the FIRST entry seeds there and refuses. Asserts: 0 core
  strikes; a `NoCoreEntry` place; the uncut `NoCoreEntry` area is at most
  the bowl area; each `NoCoreEntry` place box is in the bowl disc box
  grown by the tool radius; the floor-level cuts span the flat
  (two stepovers of slack). The bound: the bowl is the stock cells
  (1 mm grid) with `x <= 10` where the model is under the stock top:
  6,330 mm². Measured now: 1,467 mm².
- NEW `a_refused_later_entry_moves_along_its_cut`: a cone pit (slope 0.4)
  round (-25, -25) and a flat floor for `x > 0`. A LATER entry stands in
  the pit and refuses. Asserts: 0 core strikes; a `NoCoreEntry` place;
  the `NoCoreEntry` area is at most one stepover square of op 1
  (3.16 × 3.16 = 9.99 mm²), because the next pass, one stepover away,
  cuts the stock beside the skipped points. Measured now: 2 mm².
- New helpers: `op1_at` (op 1 with another depth per pass) and
  `rough_over` (the stock half width and the op as arguments); `op1` and
  `rough` call them with the old values.

In `crates/rs_cam_core/src/adaptive3d/tests.rs`:
- NEW `a_lower_level_leaves_the_part_under_a_no_core_entry_outline` (the
  pin for injection B): a `NoCoreEntry` record at Z 6 (10 × 10 square) and
  one at Z 2. The call at Z 3 on a 40 × 40 region keeps 1,500 mm², keeps
  no part with the centre of the square, keeps the Z 2 outline, and
  records one 100 mm² piece at Z 3.

## Injections (each restored with `command cp -f` from a copy outside the repository; `cmp` confirms)

- A, `core_entry_refused` always `false`: k5 `FAILED. 4 passed; 3 failed`
  (the pit: "the generation names a plunge ... depth_mm:
  6.015803631264039"; bowl and flat: 25 core strikes; corner pit: 3 core
  strikes).
- R1, no first-entry new plan (`entry_retries < ENTRY_RETRY_CAP && false`,
  the outline is left as in option 3): k5 `FAILED. 6 passed; 1 failed`,
  "the uncut area 10951 mm2 is larger than the bowl (6330 mm2)".
- R2, `reenter_cut` finds no point (the whole cut is skipped): k5
  `FAILED. 6 passed; 1 failed`, "the uncut area 90 mm2 is larger than one
  stepover square".
- B, `leave_no_core_entry_parts` keeps the regions: lib
  `FAILED. 0 passed; 1 failed`, "the level keeps the region without the
  10 x 10 outline: 1600". The k5 fixtures stay green under B: the lower
  level entry refuses by itself there.
- After the restore: k5 `ok. 7 passed; 0 failed`; lib
  `ok. 1 passed; 0 failed`.

## Gates (`test result:` lines)

- `a_non_centre_cutting_tool_never_plunges_into_stock_g_centrecut`: `ok. 3 passed; 0 failed`.
- `a_turning_descent_holds_the_core_dwell_rule_p22_0c`: `ok. 3 passed; 0 failed`.
- k5 file: `ok. 7 passed; 0 failed`.
- `adaptive3d_plan_matches_merged_path_g_plansimgap`: `ok. 2 passed; 0 failed`.
- `adaptive3d_planner_never_ahead_of_emitted_path`: `ok. 2 passed; 0 failed`.
- `--lib -- adaptive3d`: `FAILED. 114 passed; 6 failed; 7 ignored` (one
  new test passes). The same 6 as HEAD:
  `planner_sim_dexel_parity_contour_parallel`,
  `planner_sim_dexel_parity_contour_parallel_world_stock_declared`,
  `planner_sim_dexel_parity_geodesic_adaptive`,
  `planner_sim_dexel_parity_geodesic_adaptive_world_stock_declared`,
  `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44`,
  `a_fresh_level_cuts_the_band_of_a_sweep_region_p43`.
- `adaptive3d_emission_byte_parity`: `FAILED. 1 passed; 5 failed`, the
  same move counts as HEAD (expected/actual 382/371, 421/410, 1124/1123,
  1455/1439, 864/841). Not re-blessed.
- viz `--lib` (`-j 4 -- --test-threads 2`, alone): `ok. 774 passed; 0 failed; 2 ignored`.
- `rs_cam_mcp`: `ok. 43 passed; 0 failed`.
- Workspace clippy (heavy-tests, research, test-support, `-D warnings`):
  rc 0, clean.
- `rustfmt --edition 2024 --check`: clean on the five changed files.

## Real job (release CLI and GUI rebuilt from this tree, 2026-12-20 00:05)

The project file changed under this work: it is untracked now and has no
id 44. The command drops 44 from the skip list:
`rs_cam_cli project planning/rivmap_block_job/nz_wanaka_wide.toml --skip 0,1,2,40,3,11,28,46,47,48,49,15,17,45,24 --summary --emit-gcode front.nc`.

Run `run_final` (scratchpad). Its `front.nc` is byte-identical to the
earlier run of this design (`run_opt21b`, before the doc and sentry
edits), so the planner numbers of that run hold.
- 0 `non_centre_cutting` entries in `front.nc` and `summary.json` (HEAD: 1
  in the header, 3 in the summary).
- Findings: only `geom.rough_left_stock` (HEAD also had
  `safety.non_centre_cutting_plunge` twice).
- TP18 runtime 455.52 s (no change).
- TP20 runtime 1475.40 s (HEAD 1474.19 s, +1.2 s). Move count 28164
  (HEAD 28033). Cutting distance 81963.0 mm (HEAD 81902.1 mm). 0
  collisions. Total runtime 1930.91 s.
- One refused entry (planner log of `run_opt21b`): X309.28 Y260.09
  Z18.30, a later entry (the perimeter sweep) of region 12 at Z16.75.
- `NoCoreEntry` pieces, about 345 mm² in total: Z16.75 region 12,
  327.7 mm² (X300.28..318.43 Y251.09..269.14), and at Z13.0 the part under
  it (3.3 + 12.4 + 1.3 mm²).

## Back bulk rough, link move 31844 (no fix)

The finding stays, word for word: "a fed link cuts stock it was planned to
cross in air or on cut ground: link move 31844 removes 5.08 mm at (446.4,
215.3, 8.25)". The back rough has no core refusal, so this change does not
touch it. It is a fed level link near the X max of the op, after the
"Pass 104 helix entry": a planner-to-simulation stock gap near the
boundary (the G-BOUNDARYPHANTOM / G-CLIPAIR class is a likely place to
look). Not investigated further.

## Breaks

- `stamp_and_advance` and `plan_entry` return `Option` (private).
- `PlannerCursor::hold_core_block` and `core_refusals` are gone (private,
  from the option 3 tree; never committed).
- `LeftWhy` and `PlaceWhy` (public) have a new variant `NoCoreEntry`. An
  outside exhaustive match must add the arm (only `toolpath_stats.rs` has
  one in the workspace).
- The place rule of `left_stock.rs`: any `NoCoreEntry` cell sets the
  place reason.

## Open points

- `ENTRY_RETRY_CAP` (8) is a planner-time cap, not a derived constant. It
  stops a loop of new plans on an outline full of bowls. Lead to rule on
  it or on a derivation (for example, from the outline area over the bowl
  area).
- A skipped cut prefix can make the next pass beside it engage more than
  the plan says. The planner stamps only what ships, so the load gates see
  the true stock. No real-job finding shows it; no sentry pins the load.
- The op-style helix entry without a bore (`dressup::emit_helix`):
  `emit_style_entry` does not mirror it (no helix radius and pitch in the
  planner there).
- The first-entry new plan cannot hand the 2D planner a candidate list
  (`adaptive/` is not owned); it removes the bowl and seeds again.
- A small pit-and-channel fixture (pit at the origin, channel `x > 12`,
  `|y| < 14`, HALF 30) gives 2 core strikes of 1.03 mm on the perimeter
  sweep (material over tip 1.035 / 1.029 mm against the 1 mm protrusion,
  descent 6.4 and 4.8 deg). I did not check it on HEAD. It is a cut
  descent, not an entry, so the dwell rule of the sweep is the likely
  place. Not in a sentry.

## Follow-up 2026-12-20: no retry cap

Lead ruling: constants are derived or they do not exist. A refused first
entry tries the next seed until the seeds of the outline run out.
Nothing is committed.

### What I built

- `crates/rs_cam_core/src/adaptive3d/clearing.rs`: `ENTRY_RETRY_CAP` and
  the counter `entry_retries` are gone. New `requeue_without_bowl`
  (line 3421) takes the outline and the bowl, and returns the outlines to
  plan again, or `None`.
- The termination invariant (doc of `requeue_without_bowl`): the seed is a
  tool centre of the 2D plan, so it lies in the inset of the outline by the
  tool radius, and the bowl lies in the outline. Each new outline is a
  piece of the outline less the bowl. The least shrink is the bowl area
  less the bowl perimeter times the cut tolerance (the clip can move each
  bowl edge by up to the cut tolerance). A chain of new plans from an
  outline of area `A` ends after at most `A / shrink` plans. No constant
  is typed: the shrink comes from the tool radius and the cut tolerance of
  the op.
- The check: the function measures each returned piece against
  `outline area - shrink`. A `debug_assert!` holds it. In a release build a
  failed check gives `None`, and the outline stays uncut as `NoCoreEntry`
  (the branch that the cap held before). So the loop ends by construction
  in both builds. The debug assertion did not fire in any test of this
  stage.
- `crates/rs_cam_core/src/adaptive3d/left_stock.rs` (doc only, OUTSIDE the
  brief): the `LeftWhy::NoCoreEntry` doc named `clearing::ENTRY_RETRY_CAP`.
  It now names `clearing::requeue_without_bowl`.

### Where the code differs from the ruling

- The ruling says "until the candidate seeds of the outline are
  exhausted". The 2D planner gives no seed list (`adaptive/` is not
  owned); each new plan seeds at the distance-transform maximum of what is
  left. The bound is the area shrink above, not a seed count.

### The new sentry

`more_than_eight_refused_first_entries_leave_only_their_bowls` in
`crates/rs_cam_core/tests/a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut.rs`:
- Fixture: the 120 mm square plate (`WIDE_HALF`), ten cone pits (bottom
  Z 2, slope 0.2, flat at Z 7 between them). The pits stand at the first
  ten seeds of the 2D planner on that square, in its order (`PITS`). I
  measured the seeds with a planner log (a temporary `eprintln`, now
  removed): I put a pit at each accepted seed and ran again, until ten
  seeds refused. The order holds while each seed refuses, because the
  outline is the same square for any floor. Seed 8 splits the outline;
  seeds 9 and 10 are first entries of its pieces (outline 14,373 mm² at
  seed 9).
- Measured: ten refusals, then four accepted first entries; 9
  `NoCoreEntry` places (two corner bowls make one place), 3,483 mm² in
  total, 0 core strikes.
- Asserts: more than 8 pits hold a `NoCoreEntry` place; the uncut
  `NoCoreEntry` area is at most ten discs of the tool diameter round the
  pits (10,179 mm²); each `NoCoreEntry` place holds a pit; then
  `assert_inside_the_limit` (0 core strikes, no CentreCut export warning).
  The tool diameter comes from `bulk_18(false).diameter`.

### Injection (the old cap of 8 in the new loop; restored with `command cp -f`, `cmp` confirms)

- Cap 8: k5 `FAILED. 7 passed; 1 failed`: "a NoCoreEntry place holds no
  pit: LeftPlace { lo: [-3.0, -64.5], hi: [0.0, -60.0], area_mm2: 22.5,
  .. }". The left outline gives 12 places, 8 of them with no pit, and one
  place over the whole plate (5,371 mm²); the `NoCoreEntry` total is about
  6,128 mm² (no cap: 3,483 mm²). The cap also gives 1 core strike
  (move 4026, 1.025 mm over the tip).
- Note: the area bound alone does NOT catch the cap (6,128 < 10,179 mm²).
  The "each place holds a pit" check is the one that goes red.
- After the restore: k5 `ok. 8 passed; 0 failed`.

### Gates (`test result:` lines)

- k5 file: `ok. 8 passed; 0 failed`.
- `a_non_centre_cutting_tool_never_plunges_into_stock_g_centrecut`: `ok. 3 passed; 0 failed`.
- `a_turning_descent_holds_the_core_dwell_rule_p22_0c`: `ok. 3 passed; 0 failed`.
- `adaptive3d_plan_matches_merged_path_g_plansimgap`: `ok. 2 passed; 0 failed`.
- `adaptive3d_planner_never_ahead_of_emitted_path`: `ok. 2 passed; 0 failed`.
- `--lib -- adaptive3d`: `FAILED. 114 passed; 6 failed; 7 ignored`, the
  same 6 as HEAD (`planner_sim_dexel_parity_*` x4, `_p43`, `_p44`).
- clippy `-p rs_cam_core --all-targets --keep-going -- -D warnings`: rc 101
  with 2 errors, both in test files that another session holds dirty
  (`a_pocket_feeds_its_slot_first_ring_unlifted_p23d.rs:164`, a wildcard
  arm; `island_stay_down_links_o3.rs:131`, a redundant clone). No
  diagnostic names a file of this stage.
- `rustfmt --edition 2024 --check`: clean on the three changed files.
- In a failed run of the new test, a `cavalier_contours` debug assertion
  (`pline_view.rs:290`) printed in the captured output. The
  `polygon.rs` chokepoint `catch_unwind` holds it by design; the test then
  went on. It printed in the no-cap runs of the 10-pit fixture (plateau Z 9
  and Z 7); the injection runs did not print it.

### Real job (release CLI built from this tree, 2026-12-20 20:39)

Command: `rs_cam_cli_noretrycap project planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r1.toml --setup "3 Front" --summary --memory-limit 16GiB --emit-gcode front.nc`.
The tree held the dirty files of two other sessions (scallop, feeds); the
binary has them too.
- TP20 runtime 1475.40 s (commit: 1475.40 s). Move count 28164 (commit:
  28164). 0 collisions.
- Generation of op 20 (`debug_trace.summary.total_elapsed_us`): 17.75 s.
  The commit report gives no generation time. Earlier runs in
  `~/.cache/rs_cam_wide/run1..run5` (other sessions, 2026-12-19/20) give
  18.10 to 21.11 s (run5, 2026-12-20 00:11: 19.70 s). Not more than 2x.
- `NoCoreEntry` (planner log): one later-entry refusal at X309.28 Y260.09
  Z18.30, and 327.7 + 3.3 + 12.4 + 1.3 = 344.7 mm², the same pieces as the
  commit. No first entry refuses on this job, so the new-plan loop does
  not run here.
- 0 non-centre findings: no `non_centre_cutting` text in `front.nc` or
  `summary.json`.
- Wall clock 1:45, peak RSS 3.1 GB.

### Breaks

- None outside `clearing.rs`: `ENTRY_RETRY_CAP` was private.

### Open points

- The new sentry pins the seed order of the 2D planner. A change of the
  seed rule moves the pits off the seeds; the test then goes red at
  "more than 8 pits hold a place" and its `PITS` need a new measure.
- The `NoCoreEntry` place count of a cap-style defect depends on the later
  passes; a defect that left only whole bowls next to pits would pass the
  "holds a pit" check.
