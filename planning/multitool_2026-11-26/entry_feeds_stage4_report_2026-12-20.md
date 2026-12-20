# Entry feeds in the plan: Stage 4 report (2026-12-20)

Design: `entry_feeds_in_plan_design_2026-12-20.md`, section 2.4 and section
3 "Stage 4". Base: Stages 1-3 (not committed). No commit.

**Status: DONE after lead ruling 3.** Round 1 (WP22 deleted, nothing in its
place) gave 35 new golden rows (section 4). The lead ruled option 1. Round 2
gave the 36 known rows plus 4 new hash fields of `adaptive/each_face` and
`adaptive/fresh` (section 5). Lead ruling 2: bless those 4 fields (section
5a); the gates ran (section 6). Lead ruling 3: move the K6 pin 4 -> 3 and add
the Stage 4 bless-log line (section 6a). Every gate is green except the
known reds: the golden (the 36 known rows) and
`transform_provenance_fingerprints` (its 2 known pins).

## 1. What I built (round 2, option 1)

- `src/dressup/feedopt.rs`: no WP22 guard. New field
  `FeedOptParams::entry_feed: Option<EntryFeedRule>`. In the first pass,
  each fed move after the first takes `min(lift, rule.limit(move_type,
  intent, delta))`, BEFORE `smooth_feed_rates`. The delta is from the
  previous target over every move, as `EntryFeedRule::apply` reads it. A fed
  `MoveIntent::Drilling` move takes `min(lift, commanded feed)`: the rule
  exempts `Drilling` (the drill op owns the feed), so the pass must not lift
  it. The doc of `optimize_feed_rates` and of the field state both reasons.
  Unit helper `default_params`: `entry_feed: None`.
- `src/compute/execute/dressup_apply.rs`: the old field is gone; new field
  `DressupContext::entry_feed: Option<EntryFeedRule>`; the feedopt literal
  reads `entry_feed: self.ctx.entry_feed`. WP22 text deleted from the doc of
  `DressupContext::plunge_rate_mm_min` (the field stays; the entry dressup
  reads it).
- Product builds of `DressupContext` (2), with the Stage 2 builder:
  `session/compute.rs` (`apply_dressups`) and `session/compute/clip_entry.rs`
  take `EntryFeedRule::of_op(&self.inputs.operation).ok()`.
- Compiler-forced `entry_feed: None` (no op in scope; test code):
  `src/compute/execute/tests.rs` (2), `src/compute/execute/project_curve_chaining.rs`
  (2), `src/compute/obstacle.rs` (2), `src/session/compute/tests.rs` (1),
  and 29 literals in 13 files under `tests/`:
  `isoclip_link_rapid_g_isocliprapid` (1), `one_entry_rule_two_emitters_p29_8`
  (1), `an_air_lead_is_an_approach_not_a_plunge_k4` (1),
  `a_geodesic_cap_survives_every_dressup_s7_4` (1),
  `capability_link_moves_safety` (3),
  `adaptive3d_plan_matches_merged_path_g_plansimgap` (1),
  `arcfit_intent_key_cost_f1` (2), `dressup_span_invariants` (6),
  `project_curve_deviation` (4), `isoclip_entry_ramp_g_isoclipentry` (2),
  `entry_moves_stock_aware_g_rampterrain` (2),
  `adaptive3d_post_tsp_z_monotonicity` (2),
  `transform_provenance_fingerprints` (3). FeedOptParams literals:
  `a_feed_cap_binds_every_feed_stage_c38` and
  `feedopt_clamp_never_panics_wp21` take `entry_feed: None`.
- `tests/feedopt_caps_plunges_g_feedoptplunge.rs`: arm (b) and the air arm
  deleted (section 2); new arm (d) `the_pass_never_raises_a_fed_drill_move`
  (section 3); header names the owner.
- `tests/feed_optimization_refusals_wp18.rs`: doc only (lines 374-381): the
  WP22 text names the rule as the owner now.

## 2. Callers and tests of the WP22 guard (`rg` before the delete)

| Site | What it was | Now |
|---|---|---|
| `dressup/feedopt.rs` field, doc, guard, unit helper | WP22 | deleted; replaced by the rule call |
| `dressup_apply.rs:1367-1370` | the product construction | `entry_feed: self.ctx.entry_feed` |
| `feedopt_caps_plunges_g_feedoptplunge` arm (a) | session door, dial on | kept |
| same, arm (c) | generator alone | kept |
| same, arm (b) and the air arm | drove the pass with the raw field | deleted: they pinned only the field. Geometry: `entry_rule` unit tests (`a_vertical_descent_of_any_intent_takes_the_plunge_rate`, `a_vertical_link_leg_takes_the_plunge_rate`, `the_plunge_class_ends_at_its_cone`, `apply_lowers_and_never_raises`). The rule reads no engagement, so a descent through air is one case of the plunge class. |
| `c38:197`, `wp21:224-228` | `plunge_rate_mm_min: None` | `entry_feed: None` |
| `feed_optimization_refusals_wp18.rs:374-381` | doc | rewritten (doc only) |

The safety claim "an entry above the plunge or ramp feed is red" lives in
`every_arm_obeys_the_entry_feed_rule` and arm (a). The drill claim lives in
arm (d).

## 3. Sentry and injections

| Run | Result |
|---|---|
| Arm (d) on the round 1 tree (WP22 gone, no drill hold) | `test result: FAILED. 2 passed; 1 failed` — "move 2: the pass raises a fed Drilling move from its commanded 300 mm/min to 3000 mm/min" |
| Arm (d) after the fix | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| Injection I-S4a (round 1): Stage 2 `rule.apply` call removed, WP22 gone | sentry `every_arm_obeys_the_entry_feed_rule` FAILED ("41 arms run a fed move above the entry feed rule"); arm (a) FAILED ("18 of 18 plunges exceed the plunge rate; worst ratio 2.00x") |
| Injection I-S4b (named for arm (d)): delete the `MoveIntent::Drilling` hold in `feedopt.rs` | arm (d) red. The round 1 tree is this injection exactly (the hold did not exist); the result is the first row. |

Each restore: `command cp -f` from the scratchpad copy, `cmp` equal.

## 4. Round 1 (for the record)

WP22 deleted with nothing in its place: 71 changes (36 known + 35 new), all
feeds UP, no target moved. Cause A: WP22 capped a plunge before the
smoothing, so the smoothing held its neighbours; without it the neighbours
kept the lift (`v_carve/fresh` 1378 moves up to 1.95x). Cause B: the pass
lifted fed `Drilling` descents (`drill/fresh` 300 -> 3000), which the rule
exempts. Option 1 fixes both: the 35 rows are gone in round 2.

## 5. Round 2 stop: 4 new rows, per-move diff

Golden (`--test every_op_keeps_its_toolpath_g_opgolden`): `test result:
FAILED. 1 passed; 1 failed; 1 ignored` — 40 changes. Against the known 36:
added `adaptive/each_face` and `adaptive/fresh`, each `gcode_hash` and
`moves_hash`; none missing. The move dumps of all 89 arms
(`RS_CAM_OPGOLDEN_DUMP_GCODE`) against the pre-Stage-4 tree differ only in
these two arms.

| Arm | feed changes | raised | lowered | intents | targets/intents moved |
|---|---|---|---|---|---|
| `adaptive/each_face` | 72 | 0 | 72 | `ClearingCut` 60, `Linking` 12 | 0 |
| `adaptive/fresh` | 18 | 0 | 18 | `ClearingCut` 18 | 0 |

Cause: the 2D Adaptive helix entry (`EntryHelix`, ramp class). WP22 capped
only the plunge class, so feedopt lifted the helix, smoothed the
neighbours against the lift, and the generation stage then lowered the
helix alone: a step from 500 to about 1520 in one move. Option 1 applies
the whole rule (plunge AND ramp feed) before the smoothing, so the cuts
after a helix rise from 500 by `ramp_rate` x distance (200 mm/min per mm in
this arm: 500 + 200 x 1.5875 = 817.5, then 1135, then 1452.5). Examples:

```
adaptive/each_face move 19  EntryHelix   500 (both)
                   move 20  Linking      1521.3 -> 817.5
                   move 21  ClearingCut  1549.2 -> 1135.0
                   move 22  ClearingCut  1505.2 -> 1452.5
adaptive/fresh     move 10  ClearingCut  1500.0 -> 625.0  (after helix move 9 at 500)
                   move 11  ClearingCut  1521.3 -> 999.0
```

Full per-move diffs:
`/tmp/claude-1001/s/949112028092/scratchpad/s4/diff_opt1_adaptive__each_face.txt`
and `.../diff_opt1_adaptive__fresh.txt` (old = pre-Stage-4, new = round 2).

This is the direct effect of "the pass calls the rule before the
smoothing". The only way to keep these two rows is to limit the pass to
the plunge class, which is a local guard (ruled out). Lead decision: bless
the two arms (feed-only, lower), or other.

## 5a. Lead ruling 2: the diff proof and the 4-field bless

- Script: `planning/multitool_2026-11-26/entry_feeds_stage4/diff_golden_stage4.py`,
  a copy of the Stage 2 script, cut to the named arms. One change: Stage 2
  asserts that each new F EQUALS a rule feed. In Stage 4 the rule limit
  enters the smoothing, so the cuts after an entry climb from the rule feed;
  their new F lies between the rule feed and the old F. The copy asserts
  that each changed F goes DOWN and stays at or above the lowest rule feed.
  All other assertions stay: same targets, move count, move types (feed
  field removed), intents; in the program, no word other than F changes;
  in the golden, only `moves_hash` and `gcode_hash` of the named arms move.
- Inputs: the dump of the pre-Stage-4 tree and a new dump of the round 2
  tree (programs and moves, 89 arms each); the golden before and after the
  bless.
- Output: `planning/multitool_2026-11-26/entry_feeds_stage4/diff_golden_stage4_output.txt`.
  Result: PASS. `adaptive__each_face`: 72 moves lower (`ClearingCut` 60,
  `Linking` 12), new F 574.3 .. 1630.8, 72 program lines lower.
  `adaptive__fresh`: 18 moves lower (`ClearingCut` 18), new F 625.0 ..
  1447.7, 18 program lines lower. Rule (500, 500) in both arms.
- The export comment header of both arms changes with the feeds (the low
  end of the feed range and the count above the stated feed go down):
  each_face "818 to 3000 .. 520 of 598" -> "659 to 3000 .. 471 of 598";
  fresh "1500 to 2226 .. 456 of 561" -> "625 to 2226 .. 441 of 561".
- Bless: `RS_CAM_BLESS_OPGOLDEN_FIELDS=moves_hash,gcode_hash
  RS_CAM_BLESS_OPGOLDEN_ARMS=adaptive/each_face,adaptive/fresh`. The toml
  diff is exactly 4 lines:

| Arm | Field | Old | New |
|---|---|---|---|
| `adaptive/each_face` | `moves_hash` | `3463f7b091d04e54` | `6603f9631f7d5bbe` |
| `adaptive/each_face` | `gcode_hash` | `20e5eb67a19af23e` | `47f681a44f6831e8` |
| `adaptive/fresh` | `moves_hash` | `6f82b848d2ec8489` | `e4a0e58af6144a84` |
| `adaptive/fresh` | `gcode_hash` | `c6f5c30211d1ad2b` | `237574578f787705` |

  The new values agree with the round 2 compare log. The bless log in the
  doc of `every_op_keeps_its_toolpath_g_opgolden.rs` has no Stage 4 line:
  that file is not mine (the lead adds the line, or tells me to).

## 6. Gate (after lead ruling 2)

| Command | Result |
|---|---|
| `--lib -- feedopt` | `test result: ok. 10 passed; 0 failed` |
| `--lib -- entry_rule` | `test result: ok. 15 passed; 0 failed` |
| `--lib -- feed_modulation` | `test result: ok. 28 passed; 0 failed` |
| `--test a_job_with_each_finding_exports_and_names_it_k6` | `test result: FAILED. 2 passed; 1 failed` (section 8, point 1) |
| `--test feed_modulation_is_a_project_switch_p31` | `test result: ok. 4 passed` |
| `--test plunge_guard_p3` | `test result: ok. 8 passed` |
| `--test plunge_guard_bandless_p3` | `test result: ok. 4 passed` |
| `--test a_feed_cap_binds_every_feed_stage_c38` | `test result: ok. 4 passed` |
| `--test feedopt_clamp_never_panics_wp21` | `test result: ok. 2 passed` |
| `--test feed_optimization_refusals_wp18` | `test result: ok. 4 passed` |
| `--test feedopt_caps_plunges_g_feedoptplunge` | `test result: ok. 3 passed` |
| `--test isoclip_link_rapid_g_isocliprapid` | `test result: ok. 4 passed` |
| `--test one_entry_rule_two_emitters_p29_8` | `test result: ok. 6 passed` |
| `--test an_air_lead_is_an_approach_not_a_plunge_k4` | `test result: ok. 2 passed` |
| `--test a_geodesic_cap_survives_every_dressup_s7_4` | `test result: ok. 1 passed` |
| `--test capability_link_moves_safety` | `test result: ok. 17 passed` |
| `--test adaptive3d_plan_matches_merged_path_g_plansimgap` | `test result: ok. 2 passed` |
| `--test arcfit_intent_key_cost_f1` | `test result: ok. 0 passed; 0 failed; 1 ignored` |
| `--test dressup_span_invariants` | `test result: ok. 7 passed` |
| `--test project_curve_deviation` | `test result: ok. 1 passed; 0 failed; 1 ignored` |
| `--test isoclip_entry_ramp_g_isoclipentry` | `test result: ok. 7 passed` |
| `--test entry_moves_stock_aware_g_rampterrain` | `test result: ok. 5 passed` |
| `--test adaptive3d_post_tsp_z_monotonicity` | `test result: ok. 2 passed` |
| `--test transform_provenance_fingerprints` | `test result: FAILED. 1 passed; 2 failed` — the 2 known pins only: `three_pass` (42, ..) against (41, ..), `arc_raster` (65, ..) against (62, ..), as in the Stage 2 report |
| `--test every_op_keeps_its_toolpath_g_opgolden` | `test result: FAILED. 1 passed; 1 failed; 1 ignored` — `every_arm_obeys_the_entry_feed_rule` passes; 36 changes, the row list equals the 36 known rows exactly |
| `-p rs_cam_viz --lib -j 4 -- --test-threads 2` | `test result: ok. 774 passed; 0 failed; 2 ignored` |
| `-p rs_cam_mcp` | `test result: ok. 43 passed` (and one empty binary: 0 passed) |
| `-p rs_cam_cli` | 23 binaries, each `test result: ok.`, 0 failed (largest: 88 passed) |
| workspace clippy (root "Full lint") | first run: 1 error, `unfulfilled_lint_expectations` on `clippy::indexing_slicing` in `feedopt_caps_plunges_g_feedoptplunge.rs:65` (the deleted helpers held the indexing). Fix: that lint removed from the `#![expect]`. Second run: clean, exit 0 (only the dependency future-incompat note) |
| `rustfmt --edition 2024 --check` on every changed file | clean |

## 6a. Lead ruling 3: the K6 pin and the bless log

- `tests/a_job_with_each_finding_exports_and_names_it_k6.rs` (moved pin):
  the warning text "(4 of 16 cutting moves above)" -> "(3 of 16 cutting
  moves above)". Why: feed optimisation holds the ramp at the entry feed
  rule before the smoothing, so one cut after the ramp stays under the
  stated 1000 mm/min. The feed goes down; the top feed (1342) stays. The
  comment at lines 402-408 states the count 3 and this reason. No other
  assertion changed.
- `tests/every_op_keeps_its_toolpath_g_opgolden.rs`: a Stage 4 line in the
  bless log (doc only). It names the 2 arms, the 2 fields, the reason and
  `entry_feeds_stage4/diff_golden_stage4.py`.

| Command | Result |
|---|---|
| `--test a_job_with_each_finding_exports_and_names_it_k6` | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| `--test every_op_keeps_its_toolpath_g_opgolden` | `test result: FAILED. 1 passed; 1 failed; 1 ignored` — 36 changes; the row list equals the 36 known rows exactly |
| `rustfmt --edition 2024 --check` on both files | clean |

## 7. Breaks

- `FeedOptParams::plunge_rate_mm_min` is deleted; `FeedOptParams::entry_feed`
  and `DressupContext::entry_feed` are new required fields. No shim.

## 8. Open points

1. Closed by lead ruling 3 (section 6a): the K6 pin moved 4 -> 3.
2. Closed by lead ruling 3: the Stage 4 bless-log line is in
   `every_op_keeps_its_toolpath_g_opgolden.rs` (section 6a).
3. The 13 test files and 4 `src` test sites pass `entry_feed: None`. They
   all pass in this tree.
4. Files outside the first brief list: `session/compute.rs`,
   `session/compute/clip_entry.rs` (product, the rule build), the
   compiler-forced literal sites of section 1, and the golden toml (4
   fields, by lead ruling 2).
