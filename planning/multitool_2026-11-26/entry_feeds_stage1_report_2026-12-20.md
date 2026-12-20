# Entry feeds in the plan: Stage 1 report (2026-12-20)

Design: `entry_feeds_in_plan_design_2026-12-20.md`, section 3 "Stage 1".
Status: implemented, gates green, not committed.

## 1. Diff by path

### `crates/rs_cam_core/src/feeds/entry_rule.rs`

- New `pub enum EntryFeedBinding { PlungeRate, RampFeed }`.
- New `pub(crate) fn plunge_limit(plunge, move_type, delta) -> Option<f64>`.
  It calls `classify_move` (the one plunge test) and names every
  `MotionClass` arm.
- New private `fn stated_ramp_mm_min(op) -> Option<f64>`:
  `op.entry_feed_rate().filter(usable)`. It is the one owner of the
  "usable ramp feed" rule.
- New `pub struct EntryFeedRule { plunge: EntryPlungeFeed, ramp_mm_min: f64 }`
  (private fields), with `pub(crate) of_op`, `of_op_for_tests`
  (`cfg(any(test, feature = "test-support"))`), `plunge`, `ramp_mm_min`,
  `limit` and `apply`. `limit` follows the table of section 2.1; every
  `MoveType` and `MoveIntent` variant is named, no wildcard. `apply` lowers
  the F value of each fed move after the first; it never raises, it moves no
  target, and it does not write `Move::feed_cap`.
- `ConfiguredEntry::planned_feed_mm_min` (Ramp/Helix arm) and
  `planned_chip_mm` (`second_write`) read `stated_ramp_mm_min`.
- 9 new unit tests (section 3).

### `crates/rs_cam_core/src/session/emitted_feeds.rs`

- `StatedFeeds::of`: `ramp` is `EntryFeedRule::of_op(op).ok().map(|r| r.ramp_mm_min())`.
  The doc of the field states it.
- 1 new unit test.

`feeds/CLAUDE.md`: not changed. Its file map names `entry_rule.rs`
already. Stage 6 adds the owner and the sentry name.

## 2. Where the code differs from the design

1. `planned_feed_mm_min` reads `stated_ramp_mm_min`, not `EntryFeedRule`.
   Reason: no behaviour change. With `EntryFeedRule` the Ramp/Helix arm
   changes in two cases: (a) an op with a usable entry feed and no usable
   plunge rate gives `Err(NoPlungeRate)` in place of the entry feed;
   (b) a `DescentIsCut` op with no entry feed gives the plunge rate in
   place of `Err(DescentIsCut)`. The fallback (`door_plunge`) stays in
   `planned_feed_mm_min`. The usable-ramp rule has one owner
   (`stated_ramp_mm_min`), which `EntryFeedRule::of_op` also reads.
2. `apply` is in Stage 1 (section 2.1 lists it; injection I6 needs a
   Stage 1 test). No production code calls it yet.
3. `StatedFeeds::of` follows the design. It changes the stated ramp feed in
   three edge cases: entry feed set but not usable (0, negative, not
   finite): old = that value, new = plunge rate; no usable plunge rate and
   an entry feed: old = entry feed, new = `None`; plunge rate not usable and
   no entry feed: old = that value, new = `None`. The K6 and P31 texts did
   not change (section 4). Open point 1.

## 3. Tests and injections

New tests (`cargo test -p rs_cam_core -q --lib <filter>`):

| test | table row / claim |
|---|---|
| `a_rapid_has_no_entry_feed_limit` | row 1 |
| `a_drill_move_is_exempt_from_the_entry_feed_rule` | row 2 |
| `a_vertical_descent_of_any_intent_takes_the_plunge_rate` | row 3, all 12 non-drill intents |
| `a_vertical_link_leg_takes_the_plunge_rate` | row 3, `Linking` 0.5 mm down |
| `a_ramp_or_helix_entry_takes_the_ramp_feed` | row 4 |
| `a_move_outside_the_plunge_class_and_not_a_ramp_has_no_limit` | row 5 |
| `the_plunge_class_ends_at_its_cone` | 14 deg (cone - 1) plunge; 16 deg (cone + 1) not; cone read from `PLUNGE_CLASS_HALF_ANGLE_DEG` |
| `apply_lowers_and_never_raises` | `apply`: lowers 2, keeps 100 below 240, moves no target |
| `the_rule_of_an_op_reads_its_plunge_and_ramp_feeds` | `of_op`: ramp, clamp at cut feed, fallback, unusable entry feed, no plunge rate |
| `the_stated_ramp_feed_is_the_ramp_feed_of_the_entry_rule` (emitted_feeds) | `StatedFeeds::of` reads the rule |

The feeds 240, 900 and 3000 mm/min in the tests are test inputs, not
product constants.

Injections (each applied to a copy, run, then the file restored with a copy
from outside the repository; `cmp` showed both files equal to the copy
after the run):

| # | injection | result | red tests |
|---|---|---|---|
| I2 | ramp arm returns `plunge()` only | red, 3 failed | ramp_or_helix, apply, cone |
| I3 | `Linking` exempt (with `Drilling`) | red, 3 failed | vertical_descent_of_any_intent, vertical_link_leg, apply |
| I6 | `apply`: `feed > cap` to `feed != cap` (raises) | red, 1 failed | apply_lowers_and_never_raises |
| - | `Drilling` takes the plunge arm | red, 1 failed | drill_move_is_exempt |
| - | `Rapid` not exempt | red, 1 failed | rapid_has_no_entry_feed_limit |
| - | row 5 intents get the ramp feed | red, 3 failed | move_outside_the_plunge_class, apply, cone |
| - | cone widened (`MotionClass::Ramp` is a plunge) | red, 4 failed | move_outside, ramp_or_helix, apply, cone |
| - | `stated_ramp_mm_min` without `usable` | red, 2 failed | rule_of_an_op, stated_ramp_feed (emitted_feeds) |
| - | `StatedFeeds::of` old form `entry_feed_rate().or(plunge)` | red, 1 failed | stated_ramp_feed_is_the_ramp_feed_of_the_entry_rule |

## 4. Gates (through `scripts/cargo_lane.sh`, each in `timeout`)

- core `--lib entry_rule`: `test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 3025 filtered out`
- core `--lib emitted_feeds`: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 3038 filtered out`
- `--test a_job_with_each_finding_exports_and_names_it_k6`: `test result: ok. 3 passed; 0 failed`
- `--test feed_modulation_is_a_project_switch_p31`: `test result: ok. 4 passed; 0 failed`
- viz `--lib` (`-j 2 -- --test-threads 2`): `test result: ok. 774 passed; 0 failed; 2 ignored`
- `-p rs_cam_mcp`: `test result: ok. 43 passed; 0 failed` and `ok. 0 passed` (doc tests)
- `clippy -p rs_cam_core --all-targets -- -D warnings`: clean (no warning,
  no error). The peer files in the working tree were in the build.
- `rustfmt --edition 2024 --check` of the two files: clean. `git status`
  after rustfmt: no other file changed.

No golden moved. No K6 or P31 text moved. No stop rule of section 5 fired.

## 5. Breaks

None. No public item is removed. `StatedFeeds::ramp` keeps its type; its
value changes only in the edge cases of section 2 item 3.

## 6. Open points

1. Section 2 item 3: the stated ramp feed of an op with no usable plunge
   rate is now `None`. Generation refuses such an op (S11), so it has no
   result and no record; I did not prove this for every door.
2. `planned_feed_mm_min` keeps its own fallback (`door_plunge`); section 2
   item 1 gives the reason. The lead decides if Stage 3 or later moves it
   into `EntryFeedRule`.
3. `apply` and `limit` have no production caller yet (Stage 2 and Stage 3).
