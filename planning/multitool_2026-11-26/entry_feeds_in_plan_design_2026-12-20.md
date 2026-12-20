# Entry feeds in the plan: one owner (design, 2026-12-20)

Status: design only. No code is changed. Input report:
`planning/multitool_2026-11-26/air_plunge_feed_2026-12-20.md` (below: "the
report"). Sibling design (not implemented, `rg PlungeFrom` finds nothing):
`extra_cut_links_design_2026-12-20.md`.

Marks: [C] read in the code, [M] measured in a campaign file, [I] inferred,
[NV] not verified.

## 0. Premise check (read first)

1. This design is a SAFETY and PARITY design. It does not save time in the
   default mode (`cap_only`). It adds time in some places.
2. Open point 2 (false "into stock" landings, 5.63 min on R1) does NOT pay
   with O1 kept. A false `Plunge` landing is a vertical leg. The geometric
   plunge rule caps every vertical fed descent at the op plunge rate,
   whatever its intent. The `Ride` landings of the same op (3917 vertical
   `linking` descents) already run at F 240 under `cap_only` [M report §1
   item 1, table row "extra down linking"]. So a re-classed landing keeps
   F 240. Saving with O1 kept: 0 min [I]. The 5.63 min is available only
   with option B (section 6).
3. For the same reason, the L-LAND gain of the sibling design (R1 about
   10.3 min, R3 about 2.6 min, its §E4) needs option B. Its air part is a
   vertical `Linking` leg, and the guard caps it at the plunge rate [C
   `dressup/feed_modulation.rs:2048-2059`, `adaptive_feed_modulate_with_materials`].
4. What the design fixes: (a) open point 1, `off` mode sends vertical
   descents into stock at the axis rate (R1 op 45: 554 `finishing_cut`
   descents, 319.4 mm³, F 1510-1543, depth to 1.80 mm against a plunge rate
   of 240) [M report §6.1]; (b) open point 4, ramp entries above the stated
   ramp feed (R3 3657 against 240) [M report §6.4]; (c) `full` mode can lift
   a ramp entry above the ramp feed [C]; (d) the planner costs a landing at
   the cut feed, the machine runs it at the plunge rate [C].

## 1. Recommendation (five lines)

1. Put the entry feed rule in ONE pure type, `EntryFeedRule`, in `feeds/entry_rule.rs`.
2. Run it as a generation stage on every op, before `cap_feeds_at_axis_rates`. The `off` path then obeys O1.
3. The modulator calls the same rule last before `feed_cap`. Delete its inline Phase 3 guard and the feedopt WP22 guard.
4. The link planner costs each hop leg at the feed that the rule gives (option A). Plan = G-code.
5. Do not fix open point 2 now (0 min with O1). Ask the operator for option B; that is the only time gain.

## 2. The decided design

### 2.1 The owner: `EntryFeedRule` (`crates/rs_cam_core/src/feeds/entry_rule.rs`)

Put it next to `EntryPlungeFeed` (line 398, [C]).

```rust
/// O1 and the ramp rule as one pure rule. Private fields; `of_op` is the
/// one builder (tests: `of_op_for_tests`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntryFeedRule {
    plunge: EntryPlungeFeed,   // the op plunge rate (O1)
    ramp_mm_min: f64,          // op.entry_feed_rate() if usable, else plunge
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryFeedBinding { PlungeRate, RampFeed }

impl EntryFeedRule {
    pub(crate) fn of_op(op: &OperationConfig) -> Result<Self, EntryNoNumber>;
    pub fn plunge(&self) -> EntryPlungeFeed;
    pub fn ramp_mm_min(&self) -> f64;
    /// The highest feed the rule allows for this move, or None (no limit).
    pub fn limit(&self, move_type: MoveType, intent: MoveIntent, delta: [f64; 3])
        -> Option<(f64, EntryFeedBinding)>;
    /// Lowers every fed move of `toolpath` to `limit`. Never raises.
    /// Returns the number of moves it lowered. No index moves.
    pub fn apply(&self, toolpath: &mut Toolpath) -> usize;
}
```

`limit` (one table, every arm named, no wildcard):

| move | limit | binding |
|---|---|---|
| `MoveType::Rapid` | `None` | - |
| intent `Drilling` | `None` (the cycle owns its feed; `DescentIsCut`) | - |
| `classify_move(..) == MotionClass::Plunge`, any other intent (`Linking`, `FinishingCut`, `ClearingCut`, `EntryPlunge`, `EntryApproach`, `EntryRamp`, `LeadIn`, ...) | `plunge.mm_min()` | `PlungeRate` |
| intent `EntryRamp` or `EntryHelix`, not plunge class | `ramp_mm_min` | `RampFeed` |
| every other move | `None` | - |

- `classify_move` stays the one plunge test (`machine/kinematic_utilization.rs:136-159`,
  15° cone, `PLUNGE_CLASS_HALF_ANGLE_DEG` line 84) [C].
- `ramp_mm_min` uses the rule of `ConfiguredEntry::planned_feed_mm_min`
  (`entry_rule.rs:844`): `op.entry_feed_rate().filter(usable)`, else the
  plunge feed [C]. `planned_feed_mm_min` then reads `EntryFeedRule` for the
  Ramp/Helix arm (one owner of the fallback).
- `StatedFeeds::of` (`session/emitted_feeds.rs:65-72`) today uses
  `entry_feed_rate().or(plunge)` WITHOUT the `usable` filter [C]. It must read
  `EntryFeedRule::of_op(op).ok().map(|r| r.ramp_mm_min())`. The two
  fallbacks then cannot drift.
- An op with no usable plunge rate has no rule (`EntryNoNumber::NoPlungeRate`, S11).
  `apply` does not run. This matches the modulator today: no plunge rate, no
  `ModulationContext` [C `session/compute.rs:2505`].
- `Move::feed_cap` is NOT used. It is a load cap (C38 §15). It prints in the
  `Move` Debug output, so it enters the fingerprints. `MoveCap` and
  `SimulationCutTrace::capped_moves` read it [C `toolpath.rs:141-152`,
  `limits/sample.rs`, `stock/simulation_cut.rs`]. The rule writes the F value only.

### 2.2 Call site 1: the generation stage (`crates/rs_cam_core/src/session/compute.rs`)

In the generation path (~lines 769-790) [C], the order becomes:

```
apply_dressups → clip_and_split_entries → max_depth_steps
  → EntryFeedRule::apply      (NEW: one call, every op)
  → cap_feeds_at_axis_rates   (stays the last stage that writes a feed)
  → entry_records
```

- Build the rule once with `EntryFeedRule::of_op(&self.context.<op>)`. With
  `Err(NoPlungeRate)` skip the stage. Do not emit a finding: the modulator
  already reports S11.
- The stage adds no `ReconcileSet` channel. It moves no index, like
  `cap_feeds_at_axis_rates` [C].
- The emitters stay as they are. They write a draft feed. The stage
  enforces the rule. This includes the lap ladders: `RestEntryRamp`
  (`dressup/mod.rs:1292`, `EntryRamp` at `cfg.feed_rate`) and pencil
  `emit_entry_descent` (`finish/pencil/emission.rs:401`, `EntryRamp` at
  `params.feed_rate`) [C]. Reason: `PencilParams` has 33 struct literals [C,
  `rg "PencilParams \{"`]. A new field there is a big edit for no new
  behaviour. Change the doc of `RestEntryRamp` (`dressup/mod.rs:850`): the
  laps run at the ramp feed of the op (`EntryFeedRule`), not at the cut feed.

### 2.3 Call site 2: the modulator (`crates/rs_cam_core/src/dressup/feed_modulation.rs`)

- `ModulationContext.plunge_rate_mm_min: f64` (line 949) becomes
  `entry_feed: Option<EntryFeedRule>`. `None` replaces the
  `f64::INFINITY` that tests use to switch the guard off (for example
  `tests/plunge_guard_ab_p3.rs` arm A, `tests/every_machine_limit_runs_through_every_move_p20c.rs:184`) [C].
  Blast: 20 `ModulationContext {` literals in 16 files [C, `rg`].
- Delete the inline Phase 3 block (~2030-2059). In its place:
  `if let Some(rule) = ctx.entry_feed && i > 0 { if let Some((cap, b)) = rule.limit(..) && new_feed > cap { new_feed = cap; binding = b.into(); } }`.
  It stays before the `feed_cap` arm and before the per-axis arm.
- `BindingConstraint` (`tool_load/verdict.rs:34`) gets a new variant
  `RampFeed`. `PlungeRate` stays. Sites that name every variant [C, `rg BindingConstraint::FeedCap`]:
  `tool_load/verdict.rs:117`, `session/compute.rs:1650`, `limits/mod.rs:358`,
  `tests/chipload_boundary_g_chip_ulp.rs:678-693`.
- `should_skip_modulation` (1061-1087) stays. The skipped intents keep the
  feed of the generation stage, which already obeys the rule.
- `session/compute.rs:2505` builds `entry_feed: Some(EntryFeedRule::of_op(operation).ok()?)`.
- Update the module doc lines 51-62: the guard is `EntryFeedRule::limit`.

### 2.4 Delete: the feedopt WP22 guard (`crates/rs_cam_core/src/dressup/feedopt.rs` ~178-236)

The generation stage runs after every dressup, so it lowers what feedopt
lifts. WP22 becomes a second owner. Delete it and the field
`FeedOptParams::plunge_rate_mm_min` (set at `compute/execute/dressup_apply.rs:1370`) [C].
In `tests/feedopt_caps_plunges_g_feedoptplunge.rs`: arm (a)
`a_generated_pocket_holds_no_plunge_above_the_plunge_rate` (line 191) runs
through the session and stays green. Arm (b)
`the_pass_caps_a_vertical_descent_and_leaves_a_lateral_move` (line 306)
drives the pass directly. Delete arm (b); the unit tests of `limit` cover
the geometry. Arm `the_generator_alone_...` (line 250): keep; read it first [NV].

### 2.5 Call site 3: the link planner costs what the machine runs (option A)

- `machine/kinematics.rs:1005` `surface_link_time(from, path, feed_rate, kinematics, max_feed, rapid_feed)`
  gets one new argument `plunge: Option<EntryPlungeFeed>`. Each fed leg of
  plunge class costs at `min(feed_rate, plunge)`. The plunge-class test has
  one owner: `pub(crate) fn plunge_limit(plunge: EntryPlungeFeed, move_type, delta) -> Option<f64>`
  in `entry_rule.rs`. `EntryFeedRule::limit` calls it, and
  `surface_link_time` calls it for each leg it builds. A link leg has no
  ramp intent, so the ramp arm is not needed there.
- Callers [C, `rg surface_link_time`]: `finish/surface_link.rs:1613`,
  `finish/pencil/emission.rs:879`, `finish/unified_finish/region_routing.rs:663`,
  `machine/kinematics.rs:966` (`retract_saves_time`), and the tests at
  `kinematics.rs:2589, 2607`. Each caller passes
  `EntryPlungeFeed::of_op_plunge_rate(Some(<its plunge_rate>)).ok()`.
- Effect: a hop whose landing is vertical now costs its real time. Some hops
  become retracts. Paths can move (finish paths may move: no new flag, the
  plan becomes faster or equal by the planner's own measure).
- `region_routing.rs:545` states a lower-bound proof on `surface_link_time`.
  A slower true time keeps a lower bound valid [I]. Read the proof [NV].

### 2.6 Not changed

- O1 text and `EntryPlungeFeed` stay. No runtime dial: the rule has no
  mode input.
- `MACHINED_GROUND_CLEARANCE_MM` = 0.5 (`toolpath.rs:35`) stays [C].
- `landing_at`, `FLUSH_EPS_MM` (`surface_link.rs:524-542`) and `LiveChain`
  stay (open point 2 waits for option B).
- Adaptive3d has a second, slope-based rule: `clearing.rs:1402-1418` keeps
  the VERTICAL speed at or below the plunge rate [C]. In the 15° cone the
  generation stage lowers such a move by at most 1/cos(15°) = 1.035 (3.5 %)
  [I, math]. This is the same as the modulator does today under `cap_only`.
  Do not touch `adaptive3d/` (peer edits in the working tree).

## 3. Edit list (in order, one implementer per stage)

Gate commands go through `scripts/cargo_lane.sh` and `timeout`. "Core lib"
= `cargo test -p rs_cam_core -q --lib <filter>`.

### Stage 1: the rule (no behaviour change)

- Files: `feeds/entry_rule.rs`, `session/emitted_feeds.rs`.
- Add `EntryFeedRule`, `EntryFeedBinding`, `plunge_limit`, unit tests of
  `limit` (one test per table row, plus a 14° and a 16° descent, plus a
  `Linking` vertical leg). `planned_feed_mm_min` and `StatedFeeds::of` read it.
- Gate: core lib `entry_rule` and `emitted_feeds`; `--test a_job_with_each_finding_exports_and_names_it_k6`;
  `--test feed_modulation_is_a_project_switch_p31`. No golden moves. If a
  K6/P31 text changes, the `usable` filter changed a ramp value: stop and report.

### Stage 2: the generation stage (the sentry turns green)

- Files: `session/compute.rs`, `dressup/mod.rs` (doc of `RestEntryRamp`),
  the sentry file (section 4), the golden data.
- Gate: the sentry; `--test every_op_keeps_its_toolpath_g_opgolden`;
  `--test transform_provenance_fingerprints` [NV name: find it with `rg`];
  K6 and P31 tests; `--test a_lifted_link_lands_as_an_entry_b20`;
  `--test one_entry_rule_two_emitters_p29_8`; viz `--lib`; mcp; cli tests
  (smoke fingerprints run with no modulation [M report §5 B]).
- Goldens that move, and why: only F values, never a target.
  - arms with a lap ladder: `pencil/rest`, `scallop/rest`, `scallop/iso_field_rest`,
    `scallop/regions_rest`, `unified_finish/rest`, `steep_shallow/rest*`;
  - arms where feedopt lifts a ramp or a helix: `face/fresh`, `pocket/*`;
  - arms with a vertical `FinishingCut`, `ClearingCut` or `Linking` descent above the plunge rate.
  P31 counted 40 of 89 arms above a stated feed at generation [M
  `feeds_contract_2026-11-03/phases/P31_OPERATOR_RULINGS_2026-11-15.md`].
  Expect about that set. Report the exact list.
- Then (lead or implementer, frozen CLI, report §7 commands): R1 and R3 total
  time, `cap_only` and `off`, before and after. Report the minutes.

### Stage 3: the modulator reads the rule

- Files: `dressup/feed_modulation.rs`, `tool_load/verdict.rs`,
  `limits/mod.rs`, `session/compute.rs` (2505, 1650), the 20
  `ModulationContext` literals.
- New arm in `tests/plunge_guard_p3.rs`: `full` mode, an `EntryRamp` move
  with headroom stays at or below the ramp feed, binding `RampFeed`. Red
  before (no ramp cap), green after.
- Gate: `plunge_guard_p3`, `plunge_guard_bandless_p3`, `plunge_guard_ab_p3`,
  `constrained_max_modulation_f039`, `a_feed_cap_binds_every_feed_stage_c38`,
  `chipload_boundary_g_chip_ulp`, `adaptive_feed_modulation_pipeline_f036b`,
  `every_machine_limit_runs_through_every_move_p20c`, core lib
  `feed_modulation`, viz `--lib`. The `cap_only` numbers of existing tests
  must not change.

### Stage 4: delete feedopt WP22

- Files: `dressup/feedopt.rs`, `compute/execute/dressup_apply.rs`,
  `tests/feedopt_caps_plunges_g_feedoptplunge.rs`.
- Gate: `feedopt_caps_plunges_g_feedoptplunge` (arm a), the sentry, the op
  golden (no change: the stage gives the same min) and core lib `feedopt`.

### Stage 5: option A in the link planner

- Files: `machine/kinematics.rs`, `finish/surface_link.rs`,
  `finish/pencil/emission.rs`, `finish/unified_finish/region_routing.rs`,
  `dressup/mod.rs` (only if `retract_saves_time` needs the argument).
- New test in `kinematics.rs`: a path with a 0.5 mm vertical down leg costs
  the same as a path whose leg is fed at the plunge rate. Red before (new
  argument absent: write it after the signature change with
  `plunge: None` vs `Some`; the `Some` arm fails until the leg is lowered).
- Gate: the new test; `a_lifted_link_lands_as_an_entry_b20`; the op golden
  (geometry may move here: hop or retract); every `--test` with `link` or
  `maxdepth` in the name [NV list: `rg -l relink tests/`]; R1 and R3 times.

### Stage 6: docs

- `crates/rs_cam_core/src/feeds/CLAUDE.md`, `dressup/CLAUDE.md`,
  `finish/CLAUDE.md`, `compute/CLAUDE.md`: the owner and the sentry name.
- `planning/multitool_2026-11-26/ROADMAP.md` lines ~185-189 (the "ramp to
  1780 against 240, set at generation" note) [C]: closed by this stage.

## 4. Sentry and injections

Sentry (new, stage 2): `#[test] fn every_arm_obeys_the_entry_feed_rule()`
in `crates/rs_cam_core/tests/every_op_keeps_its_toolpath_g_opgolden.rs`. It
reuses the arm table and the generation of that file (feed modulation does
not run there [I; read the header]). For each arm with a usable plunge
rate, for each fed move `i > 0`: `feed <= EntryFeedRule::of_op_for_tests(op).limit(..) + 1e-9`.
Red today: the lap ladders run at the cut feed, and feedopt lifts ramps [C
§2.2, §2.4; M P31]. If it is green today: stop (rule 1).

Unit sentries: the `limit` table tests (stage 1), the `full` ramp arm
(stage 3), the costing test (stage 5).

Injections (each must turn a named test red; revert after):

| # | injection | red test |
|---|---|---|
| I1 | delete the `EntryFeedRule::apply` call in `session/compute.rs` | the sentry |
| I2 | delete the `EntryRamp`/`EntryHelix` arm of `limit` | the sentry (rest arms) and the stage 1 ramp unit test |
| I3 | exempt intent `Linking` from the plunge arm | stage 1 `Linking` unit test; the sentry if an arm has a fed vertical link [I] |
| I4 | in the modulator, skip the rule call | `plunge_guard_p3` (existing arms) and the new `full` ramp arm |
| I5 | in `surface_link_time`, ignore `plunge` | the stage 5 costing test |
| I6 | make `apply` raise a feed to the limit | stage 1 test "a feed below the limit keeps its value" |

## 5. Stop rules

1. The sentry is green before stage 2: stop. The premise is wrong.
2. Stages 1-4 change a move TARGET in any golden (not only an F value): stop.
3. The R1 or R3 total time in `cap_only` grows after stage 2: report the
   minutes per op and stop before stage 3. The lead decides with the
   operator (the lap ladders at 240 can cost time; the operator can set the
   op `ramp_feed_rate`, `entry_feed_rate = ramp_feed_rate().min(feed)`,
   `compute/catalog.rs:2237` [C]).
4. The edit needs `Move::feed_cap`, a runtime switch, or a mode input to the
   rule: stop.
5. A blast radius exceeds the counts above (20 `ModulationContext` literals,
   4 `BindingConstraint` match sites, 4 `surface_link_time` callers plus 2
   tests): stop and report the new count.
6. A file under `adaptive3d/` or `compute/toolpath_stats.rs` must change:
   stop (peer edits).
7. Do not implement option B, L-LAND or an open point 2 fix.

## 6. Option B (operator ruling needed; not designed in)

- Ruling asked: "A vertical fed descent in AIR over machined ground may run
  at the cut feed." This is an exception to O1 for air moves.
- Change if ruled: one new arm in `EntryFeedRule::limit` (the one owner). A
  vertical `Linking` leg that the planner proved to end in air gets no
  plunge limit. The proof must come from the planner (`landing_at` says
  `Ride`), not from the modulator.
- Then open point 2 pays: the 1417 `EntryPlunge` landings (5.63 min,
  9 with volume, 0.59 mm³) [M report table §3] become rides. First run a
  probe of `required_tip_z(..) - entry.z` (`surface_link.rs:222-227, 536-542`)
  at each `Plunge` landing against the sim volume of that move. Candidate
  causes [I]: `LiveChain::break_chain` (`surface_link.rs:323`) forgets the
  cuts of earlier chains; `Snapshot` read when the setup has obstacles
  (`max_depth.rs` `extra_cut_link_read`; R1 "3 Front" obstacle state [NV]);
  the profile max of `max_clearance_tip_z_for_profile` errs high against
  `FLUSH_EPS_MM` = 0.15.
- Gain [I, report §5]: R1 op 45 about 4.4 min (9.75 to 5.39), R3 op 44 about
  0.1 min, R3 op 45 about 0.6 min; plus the open point 2 landings and the
  sibling L-LAND gain.
- Risk [M report §5]: R3 op 45 has 328 of 504 `Linking` descents that remove
  stock (1.04 mm³). Option B must keep those at the plunge rate. So B needs
  a correct "in air" proof first.

## Evidence (for the lead)

### E1. Where each entry feed is set today [C]

| source | intent | feed | file:line |
|---|---|---|---|
| dressup air lead | `EntryApproach` | plunge | `dressup/entry_descent.rs` 577, 713 |
| dressup plunge | `EntryPlunge` | plunge | `entry_descent.rs` `emit_ramp` region |
| dressup ramp | `EntryRamp` | `safety.ramp_feed.unwrap_or(plunge)` | `entry_descent.rs` ~624, 720, 840, 879, 887 |
| dressup helix | `EntryHelix` | ramp feed | `entry_descent.rs` 1155, 1313 |
| rest entry ramp (G-ISOCLIPENTRY) lap ladder | `EntryRamp` | **cut feed** | `dressup/mod.rs:1288-1292` (`cfg.feed_rate`) |
| pencil lap ladder | `EntryRamp` | **cut feed** | `finish/pencil/emission.rs:401` |
| link landing `Ride` | `Linking` | cut feed | `finish/surface_link.rs:372-386` `push_link_landing` |
| link landing `Plunge` | `EntryPlunge` | plunge | same |
| relink retract | `EntryPlunge` | plunge | `surface_link.rs` ~1717 |
| adaptive3d steep step | `ClearingCut` | vertical speed ≤ plunge | `adaptive3d/clearing.rs:1402-1418` |
| feedopt | every fed move | lifted, WP22 caps plunge class | `dressup/feedopt.rs` ~178-236 |
| modulator Phase 3 | non-skipped moves | plunge class ≤ plunge | `dressup/feed_modulation.rs:2048-2059` |

### E2. Open point 4: why ramps run above the ramp feed [C, M]

- The two lap ladders write the cut feed (E1). `FeedClass::of` counts
  `EntryRamp` as `RampEntry` [C `emitted_feeds.rs:143`], and
  `above_stated_warning` compares it with the stated ramp feed. R3 prints
  "ramp entries run up to 3657 mm/min, the stated ramp feed is 240" [M
  report §6.4]; 3657 is the cut feed of op 45 ("feeds run 240 to 3657",
  report §6.3) [M]. Which of the two ladders emits it on R3 is [NV]: the
  header sits in `job_b_T43.nc` under "Finish tier 1 scallop [R1.0]".
- `cap_only` never raises and the guard checks only plunge class, so a lap
  ladder (ramp class) keeps the cut feed [C].
- Feedopt also lifts ramps: P31 measured the Face 5 ramp at 2540 against a
  stated 500 [M P31 rulings].
- The `RestEntryRamp` doc says the laps are a peripheral cut at the cut
  feed (by design) [C `dressup/mod.rs:850`]. O1 as the brief states it says
  "a ramp runs at the ramp feed". This design follows the brief. If the lead
  wants laps at the cut feed, that is a ruling against O1; then the warning
  text, not the feed, must change.

### E3. Default mode and modes [C]

`FeedModulationSwitch` default `CapOnly` (`session/result_provenance.rs:61`).
`Off`: "the export carries the dressed feeds" (line 54-56). So today O1 holds
for non-entry vertical descents only through the modulator. Open point 1
measured the gap [M report §6.1].

### E4. Time effects [M where stated, else I]

| item | mode | effect |
|---|---|---|
| vertical `linking` descents R1 op 45 (3917) | `cap_only` | none (already 240) [M] |
| same | `off` | +about 4.4 min (5.39 to 9.75) [I from M] |
| vertical `finishing_cut` descents R1 op 45 (554) | `off` | slower, now at 240 (open point 1) [M count] |
| lap ladders | all | slower: cut feed to ramp feed; length not measured [NV] |
| option A | all | equal or faster by the planner measure; not measured [I] |
| open point 2 fix | `cap_only` | 0 min [I, §0] |

### E5. Alternatives rejected

- `Move::feed_cap` as the entry cap: mixes with the C38 load cap, moves
  fingerprints and `capped_moves` artifacts [C].
- Keep the guard only in the modulator and make `off` run the modulator
  in a "guard only" mode: a runtime dial on O1; the planner still costs a
  feed that differs from the export.
- Change every emitter to write the rule value: `PencilParams` has 33
  literals; the stage enforces it in one place. Emitters may later read
  `EntryFeedRule` when they are touched for another reason.
- Fix `landing_at`/`LiveChain` now: correct tags but 0 min with O1 (§0).

### E6. Not verified

- R1 setup "3 Front" obstacle state (decides `LiveChain` vs `Snapshot`).
- The exact test name of the transform provenance fingerprints.
- The header and generation mode of `every_op_keeps_its_toolpath_g_opgolden`
  (modulation off assumed).
- The time of the lap ladders at the ramp feed on R1 and R3.
- The `region_routing.rs:545` lower-bound proof under slower landings.
- Which lap ladder emits the R3 3657.
