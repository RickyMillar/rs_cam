# Entry feeds in the plan, Stage 5: report (2026-12-20)

Design: `entry_feeds_in_plan_design_2026-12-20.md` §2.5, §3 "Stage 5".
Operator ruling 2026-12-20: air landings stay at the plunge feed (option B
is rejected). Not committed.

## 1. What is built

- `machine/kinematics.rs` `surface_link_time` has a new argument
  `plunge: Option<EntryPlungeFeed>` (after `feed_rate_mm_min`). For each leg
  it builds, it calls `feeds::entry_rule::plunge_limit` (the one plunge-class
  test, also called by `EntryFeedRule::limit`). A leg of the plunge class
  costs at `min(feed_rate, plunge)`. `None` (no usable plunge rate, S11)
  gives no limit.
- `retract_saves_time` keeps its signature. It takes the plunge rate from
  its `RetractDescent::Plunge { rate_mm_min }` (the op plunge rate of
  Waterline and of the adaptive3d level contours), and `None` for
  `RetractDescent::Rapid` (the air-cut filter).
- The three planner callers pass
  `EntryPlungeFeed::of_op_plunge_rate(Some(params.plunge_rate)).ok()`:
  `finish/surface_link.rs` (`relink_fragments_reading`),
  `finish/pencil/emission.rs`, `finish/unified_finish/region_routing.rs`
  (`choose_link`). The lower-bound proof of `surface_time_floor` gets one
  sentence: a plunge leg only lowers the command, so the bound holds.
- New unit sentry `machine::kinematics::tests::a_vertical_landing_costs_the_plunge_feed`.

## 2. Where the code differs from the design or the brief

- The brief names `EntryFeedRule` as the source of the rate. The planner
  params hold only `plunge_rate: f64`, not an `OperationConfig`, so the
  callers build `EntryPlungeFeed` (the type that `EntryFeedRule` holds) as
  design §2.5 says. The plunge-class test is `plunge_limit`, the one that
  `EntryFeedRule::limit` calls. No raw rate enters the cost.
- `retract_saves_time` is not given a new argument (its callers include
  `adaptive3d/level_contour.rs`, stop rule 6). It reads the rate from the
  descent. Its Waterline and level-contour paths are at one Z, so no leg is
  of the plunge class there [I].
- The sentry is in `kinematics.rs` (design), not in the b20 file.
- One `cargo metadata --no-deps` call ran outside the lane (it lists the
  test targets for the scoped clippy, section 6). It builds nothing.

## 3. Sentry and injection

| state | `a_vertical_landing_costs_the_plunge_feed` |
|---|---|
| red state (signature changed, `plunge` ignored = design I5) | FAILED: "a hop with a vertical landing costs 0.4257817782665911 s; the machine runs it in 0.4792835958791796 s" (`40 passed; 1 failed`) |
| after the fix | `test result: ok. 41 passed; 0 failed` (`--lib kinematics`) |
| injection: the leg delta is always taken from `from` (`prev` not moved) | FAILED with the same message (`40 passed; 1 failed`); restored with `command cp -f`, `cmp` clean |

The tolerance is 1e-12 of the time: both sides run one `compute_cycle_time`
on the same moves. The test also asserts that the landing at the plunge feed
costs more than at the cut feed, and that a leg outside the 15 deg cone
costs the same with and without the rule.

## 4. Goldens

- `RS_CAM_OPGOLDEN_DUMP_GCODE` dumps before (HEAD tree, before the first
  edit) and after: all 178 files (89 arms, `.moves.tsv` and `.nc`) are
  byte-identical.
- `planning/multitool_2026-11-26/entry_feeds_stage5/diff_golden.py before after`:
  "89 arms compared; 0 arms moved" (`entry_feeds_stage5/diff_golden_output.txt`).
  The surface check (claim 3 of `seedring_fix/diff_golden.py`) runs only on a
  moved arm, so it did not run.
- Golden before and after: `test result: FAILED. 1 passed; 1 failed; 1 ignored`,
  43 changes. The 43 (arm, field, old, new) lines are identical before and
  after, and equal the 43 rows of seedring report §11.10.
- Nothing is blessed. No pin and no text moved.

## 5. R1 time (setup "3 Front", `--feed-modulation cap-only`)

Before: `rs_cam_cli_noretrycap` (20:39). After:
`/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_stage5` (release build
of this tree). Script: `entry_feeds_stage5/r1_counts.py` (a retract is a G0
that raises Z, counted in the `--emit-gcode` program).

| toolpath | before min | after min | before retracts | after retracts |
|---|---|---|---|---|
| 18 Face front to T | 7.59 | 7.59 | 46 | 46 |
| 20 Front bulk rough 18 mm | 24.59 | 24.59 | 15 | 15 |
| 45 Finish one tier scallop (R1.0) | 202.51 | 202.51 | 46 | 46 |
| 24 Outline profile with tabs | 9.54 | 9.54 | 20 | 20 |
| total_runtime_s | 244.24 | 244.24 | | |

The two programs are byte-identical (`cmp`). Op 45: after / before = 1.0000.

## 6. Gates (`scripts/cargo_lane.sh`, each in `timeout`)

| gate | result |
|---|---|
| `--lib kinematics` (the sentry) | `test result: ok. 41 passed; 0 failed` |
| `--lib surface_link` | `test result: ok. 15 passed; 0 failed` |
| `--test a_lifted_link_lands_as_an_entry_b20` | `test result: ok. 2 passed; 0 failed` |
| `--test one_entry_rule_two_emitters_p29_8` | `test result: ok. 6 passed; 0 failed` |
| `--test every_op_keeps_its_toolpath_g_opgolden -- every_arm_obeys_the_entry_feed_rule` | `test result: ok. 1 passed; 0 failed` |
| `--test plunge_guard_p3` | `test result: ok. 8 passed; 0 failed` |
| `--test feedopt_caps_plunges_g_feedoptplunge` | `test result: ok. 3 passed; 0 failed` |
| `--test a_job_with_each_finding_exports_and_names_it_k6` | `test result: ok. 3 passed; 0 failed` |
| `--test feed_modulation_is_a_project_switch_p31` | `test result: ok. 4 passed; 0 failed` |
| `--test every_op_keeps_its_toolpath_g_opgolden` | `test result: FAILED. 1 passed; 1 failed; 1 ignored`: the 43 known rows only (section 4) |
| `--test a_finish_ring_on_a_straight_edge_follows_the_surface_g_seedring` | `test result: ok. 3 passed; 0 failed` |
| `--test a_seed_ring_cuts_every_edge_of_its_region_g_seededge` | `test result: ok. 2 passed; 0 failed` |
| `--test island_stay_down_links_o3` | `test result: ok. 2 passed; 0 failed` |
| `--test a_scallop_ring_connector_rides_the_surface_g_tierburial` | `test result: ok. 1 passed; 0 failed` |
| viz `--lib` (`-j 2 -- --test-threads 2`, alone) | `test result: ok. 774 passed; 0 failed; 2 ignored` |
| `-p rs_cam_mcp` | `test result: ok. 43 passed; 0 failed` (and one `0 passed`) |
| `-p rs_cam_cli` | 23 binaries, each `test result: ok.` (lib 88 passed) |
| workspace clippy (root "Full lint") | exit 101 ONLY in `tests/a_scallop_cascade_ends_within_its_ring_cap_g_ringcap.rs` (`clippy::type_complexity`): an untracked file of the peer agent, not of this stage. Scoped rerun, see below |
| clippy, workspace without `rs_cam_core`, all targets, same features | exit 0 |
| clippy, `rs_cam_core --lib --profile test` (the lib test modules) | exit 0 |
| clippy, `rs_cam_core` lib, bins, and each test target that the features allow, except the peer file | exit 0 (761 test targets) |
| `rustfmt --edition 2024 --check` of the 4 changed files | clean; `git status` shows no other file changed |

## 7. Breaks

- `machine::kinematics::surface_link_time` has a new 4th argument
  `plunge: Option<EntryPlungeFeed>`. Every caller in the workspace is
  updated (3 planners, `retract_saves_time`, 2 tests). No shim.

## 8. Open points

1. Stage 5 moves nothing on the golden fixtures and nothing on R1 "3 Front".
   On R1 op 45 the retract climbs to Z 31; a landing of a few mm at F 240
   costs about 1 s at most [I], so no hop came near its retract cost. The
   cost of the planner now equals what the machine runs (the parity goal of
   design §0 item 4(d)); no path and no minute moves.
2. No product test shows a hop that flips to a retract. The unit sentry
   holds the cost rule only. A fixture with a long, slow landing could pin
   the flip if the lead wants one.
3. The air-cut filter (`RetractDescent::Rapid`) passes no plunge rate, so a
   vertical leg in an air-cut run still costs at the feed in
   `retract_saves_time`. Giving it the rate needs `dressup/mod.rs` and its
   timing struct (outside this brief).
4. R3 was not run (the brief names R1 only); the design gate lists R1 and R3.
5. Extra link and maxdepth sentries (design gate, part of the list), each
   `test result: ok.`: `a_link_between_regions_clears_standing_stock_b16` (1),
   `a_scallop_iso_field_link_clears_standing_stock_d1` (2),
   `a_lifted_link_slopes_from_its_ends_g_livelink` (5),
   `a_lifted_link_survives_the_boundary_clip_g_livelink` (1),
   `a_link_reads_the_live_stock_g_livelink` (10),
   `pencil_surface_link_g_linkload` (6),
   `a_finish_through_thick_stock_takes_depth_steps_g_maxdepth` (6),
   `a_finish_takes_depth_steps_through_the_session_g_maxdepth` (14),
   `a_finish_on_a_slope_and_a_relief_keeps_its_depth_steps_g_maxdepth` (3, 5 ignored),
   `link_stage_g_linkstage` (6), `one_link_ceiling_for_every_op_g_linkceil` (4),
   `a_machine_edit_stales_the_link_readers_b7` (4). The other `link` tests
   in the design list did not run.
6. The peer file `tests/a_scallop_cascade_ends_within_its_ring_cap_g_ringcap.rs`
   fails the workspace clippy (`clippy::type_complexity`). Its owner must fix
   it before the full lint is green.
