# Entry feeds in the plan: Stage 3 report (2026-12-20)

Design: `entry_feeds_in_plan_design_2026-12-20.md`, Stage 3. Stages 1 and
2 are not committed; this stage sits on top of them. No commit.

## 1. What I built

The modulator has no plunge guard of its own now. It calls
`EntryFeedRule::limit` (Stage 1, `feeds/entry_rule.rs`), the one owner of
the entry feed. A ramp or helix entry move is held at the op ramp feed,
binding `BindingConstraint::RampFeed`.

Diff by path:

- `src/dressup/feed_modulation.rs`: the field
  `ModulationContext::plunge_rate_mm_min: f64` goes; the new field is
  `entry_feed: Option<EntryFeedRule>` (`None` applies no entry limit, the
  control arm of a test). The Phase 3 guard (the 15 degree cone test and the
  plunge clamp) becomes one `rule.limit(move_type, move_intent, delta)`
  call; the binding comes from `EntryFeedBinding` through `From`. The
  module doc names the rule. Lib tests: `make_ctx` builds the rule from a
  `PocketConfig` with plunge 300 (helper `entry_rule_of_plunge`); the two
  `plunge_rate_mm_min = f64::INFINITY` controls become `entry_feed = None`.
- `src/tool_load/verdict.rs`: new variant `BindingConstraint::RampFeed`
  after `PlungeRate`; `ALL` has 10 members; label `"ramp-feed"`; serde
  name `ramp_feed` (enum rename rule); new
  `impl From<EntryFeedBinding> for BindingConstraint`.
- `src/limits/mod.rs`: `LimitId::of_binding` maps `RampFeed` to
  `LimitId::PlungeRate` (comment: the ramp feed is the vertical feed limit
  of an entry).
- `src/session/compute.rs`: `regime_from_binding` puts `RampFeed` in the
  `ToolLimited` arm with `PlungeRate`; the modulation context is built with
  `entry_feed: Some(EntryFeedRule::of_op(operation).ok()?)` in place of
  `plunge_rate_mm_min: operation.plunge_rate()?`. This is the one
  `ModulationContext` build of the product; the design line 1650 site has
  no literal of its own.
- `tests/plunge_guard_p3.rs`: helpers `rule(plunge, ramp)` and `guard()`;
  the context helpers take `Option<EntryFeedRule>`; new section 5 with
  `full_mode_entry_ramp_with_headroom_stays_at_the_ramp_feed`
  (`RAMP_FEED = 800`, plunge 500, commanded 1500, `EntryRamp` at 20
  degrees: feed 800, binding `RampFeed`; control `None`: 2880
  `ChiploadMax`; a `ClearingCut` on the same descent: 2880).
- The other `ModulationContext` literals (design count 20 in 16 files):
  `plunge_rate_mm_min: X` becomes `entry_feed: entry_rule_of_plunge(X)` (a
  file-local helper through `EntryFeedRule::of_op_for_tests`), and
  `f64::INFINITY` becomes `None`. Files:
  `constrained_max_modulation_f039`, `lead_in_out_feed_rates_f040`,
  `a_feed_cap_binds_every_feed_stage_c38`,
  `one_sample_depth_for_every_door_m4`,
  `the_modulator_keeps_the_lifted_feed_p11b2`,
  `a_geodesic_cap_survives_every_dressup_s7_4`,
  `a_move_holds_its_worst_sample_p20g`,
  `a_move_with_no_engagement_stays_inside_its_reach_p18`,
  `modulation_reads_the_depth_in_mm_g_axialunits`,
  `every_machine_limit_runs_through_every_move_p20c`,
  `the_modulator_reads_the_depth_gate_force_budget_rule_p16`,
  `one_engagement_before_and_after_the_simulation_k7`,
  `plunge_guard_bandless_p3`.
- `tests/chipload_boundary_g_chip_ulp.rs`: its exhaustive
  `BindingConstraint` match and list get `RampFeed`.
- `tests/plunge_guard_ab_p3.rs` (ignored instrument): doc text only; the
  two arms now read `entry_feed: None` and `entry_feed: Some(..)`.

## 2. Where the code differs from the brief and the design

- Files outside the brief list: `plunge_guard_bandless_p3.rs`,
  `chipload_boundary_g_chip_ulp.rs`, `plunge_guard_ab_p3.rs` and the 12
  literal files above. The brief names "the `ModulationContext`
  literals"; design section 2.3 names the `chipload_boundary` match. The
  compiler forces each one. None of them changes a pinned number.
- No new `LimitId`. `RampFeed` maps to `LimitId::PlungeRate`. A new
  `LimitId` widens the change to `limits/scope.rs` and to the P29-2 count
  (`LimitId::ALL.len() == 28 + 1`). Open point 1.
- Behaviour: an op whose plunge rate is set but not usable (for example 0)
  now gets no modulation, because `EntryFeedRule::of_op` refuses it. Before,
  the modulator ran with that plunge rate. The design states this.
- The comments next to the changed test literals still say "plunge
  guard". I did not reword them.

## 3. Sentry and injections

| Run | Result |
|---|---|
| New ramp arm on the old code (old API, plunge 500, assert feed <= 800) | `test result: FAILED. 7 passed; 1 failed` — got 2880 |
| New ramp arm after the change | `plunge_guard_p3`: `test result: ok. 8 passed` |
| I4: modulator skips the rule call (`ctx.entry_feed.filter(\|_\| false)`) | `plunge_guard_p3`: `FAILED. 4 passed; 4 failed` (`untagged_vertical_descent_is_capped_at_the_plunge_rate`, `zero_engagement_vertical_descent_is_capped_too`, `plunge_cone_brackets_at_fourteen_and_sixteen_degrees_through_the_modulator`, `full_mode_entry_ramp_with_headroom_stays_at_the_ramp_feed`); `plunge_guard_bandless_p3`: `FAILED. 2 passed; 2 failed` |
| I4b: modulator applies only the `PlungeRate` binding (the old guard on the new API) | `plunge_guard_p3`: `FAILED. 7 passed; 1 failed` — the ramp arm, got 2880 |

Each injection was restored with `command cp -f` from a copy outside the
repository and checked with `cmp`.

## 4. Gate

| Command | Result |
|---|---|
| `--test plunge_guard_p3` | `test result: ok. 8 passed; 0 failed; 0 ignored` |
| `--test plunge_guard_bandless_p3` | `test result: ok. 4 passed; 0 failed; 0 ignored` |
| `--test plunge_guard_ab_p3` | `test result: ok. 0 passed; 0 failed; 1 ignored` |
| `--test constrained_max_modulation_f039` | `test result: ok. 6 passed; 0 failed; 0 ignored` |
| `--test a_feed_cap_binds_every_feed_stage_c38` | `test result: ok. 4 passed; 0 failed; 0 ignored` |
| `--test chipload_boundary_g_chip_ulp` | `test result: ok. 6 passed; 0 failed; 0 ignored` |
| `--test adaptive_feed_modulation_pipeline_f036b` | `test result: ok. 10 passed; 0 failed; 0 ignored` |
| `--test every_machine_limit_runs_through_every_move_p20c` | `test result: ok. 4 passed; 0 failed; 0 ignored` |
| `--test lead_in_out_feed_rates_f040` | `test result: ok. 5 passed; 0 failed; 0 ignored` |
| `--test one_sample_depth_for_every_door_m4` | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| `--test the_modulator_keeps_the_lifted_feed_p11b2` | `test result: ok. 1 passed; 0 failed; 0 ignored` |
| `--test a_geodesic_cap_survives_every_dressup_s7_4` | `test result: ok. 1 passed; 0 failed; 0 ignored` |
| `--test a_move_holds_its_worst_sample_p20g` | `test result: ok. 5 passed; 0 failed; 0 ignored` |
| `--test a_move_with_no_engagement_stays_inside_its_reach_p18` | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| `--test modulation_reads_the_depth_in_mm_g_axialunits` | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| `--test one_engagement_before_and_after_the_simulation_k7` | `test result: ok. 2 passed; 0 failed; 0 ignored` |
| `--test the_modulator_reads_the_depth_gate_force_budget_rule_p16` | `test result: ok. 1 passed; 0 failed; 0 ignored` |
| `--test every_limit_is_a_limit_id_p29_2` | `test result: ok. 8 passed; 0 failed; 0 ignored` |
| `--test a_job_with_each_finding_exports_and_names_it_k6` (K6) | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| `--test feed_modulation_is_a_project_switch_p31` (P31) | `test result: ok. 4 passed; 0 failed; 0 ignored` |
| `--lib feed_modulation` | `test result: ok. 28 passed; 0 failed; 0 ignored` |
| `--lib limits` | `test result: ok. 14 passed; 0 failed; 0 ignored` |
| `--test every_op_keeps_its_toolpath_g_opgolden` | `test result: FAILED. 1 passed; 1 failed; 1 ignored` — `every_arm_obeys_the_entry_feed_rule` passes; `every_op_keeps_its_toolpath` fails on 36 changes, the same 36 (arm, field) pairs as Stage 2 (`pencil/rest` 3, `unified_finish/claims` 9, `fresh` 9, `no_c2_no_hookup` 9, `rest` 6). No new row. Not blessed. |
| `-p rs_cam_viz --lib -j 4 -- --test-threads 2` | `test result: ok. 774 passed; 0 failed; 2 ignored` |
| `-p rs_cam_mcp` | `test result: ok. 43 passed; 0 failed; 0 ignored` (+ doc tests 0) |
| Workspace clippy, root "Full lint" | exit 0; no warning (only the `nom`/`quick-xml` future-incompat note) |
| `rustfmt --edition 2024 --check` on each changed file | clean |

No `cap_only` number of an existing test moved: every pin above passes
with its old value.

## 5. Breaks

- `ModulationContext::plunge_rate_mm_min: f64` is removed. The new field
  is `entry_feed: Option<EntryFeedRule>`. No alias.
- `BindingConstraint` has a new variant `RampFeed` (`ALL` 9 to 10, label
  `ramp-feed`, serde `ramp_feed`). An exhaustive match outside core must
  name it; viz, mcp and cli compile clean.

## 6. Open points

1. `RampFeed` has no `LimitId` of its own; it reports as
   `LimitId::PlungeRate`. A separate `LimitId::RampFeed` needs a lead
   ruling (scope and P29-2 count).
2. The 36 golden rows stay red; they are not owned by this stage.
3. The test comments that say "plunge guard" can be reworded to "entry
   feed rule" in a later pass.
