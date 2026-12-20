# The feed of the air link plunges of the R1 finish (op 45), 2026-12-20

Question: why does the emitted G-code feed the extra-cut link plunges of
`nz_wanaka_wide_r1.toml` op 45 (setup "3 Front", max depth "auto") at a
median 830 mm/min and down to 240 mm/min, while the simulation commands
1500 mm/min (`extra_cut_air_0k/REPORT.md`, section 2, K11, K16)?

Tags: [C] code read, [M] measured (command in section 7), [I] inferred.
No production code changed. No test added.

## 1. Answer in short

1. The 0K population "linking plunges" (sim class `plunge`, intent
   `linking`, in a transit span) mixes two different moves [M R1]:
   - 4692 vertical lifts UP (the first leg of a clearance hop). Their F is
     the kinematic reach of the move (`KinematicReach`): F 833 / 897 / 1041
     (p10/p50/p90). The machine cannot go faster on a 0.55 mm Z leg, so
     these moves cost no time: 6.74 min at the emitted F and 6.74 min at the
     commanded F [I, trapezoid model].
   - 3917 vertical descents DOWN (the landing leg of a clearance hop). Their
     F is 240 mm/min, the op plunge rate, set by the geometric plunge guard of
     the modulator. They remove 0.04 mm³ in total (4 moves with volume > 0).
     They cost 9.75 min at 240 against 5.39 min at 1500 [I].
   The p50 of 830 in 0K is the median of this mix, not a feed of one move.
2. Cause: (b) for the descents (the op plunge rate, 240, through the
   Phase 3 geometric guard), (c) for the lifts (the F word holds the
   acceleration-limited peak). Not (a): no engagement sample lowers these
   moves.
3. Defect or intent: both rules exist, and they disagree.
   - B20 (`push_link_landing`) says: a landing with no stock under it is a
     "ride", a `Linking` feed at the CUT feed. The link planner costs the hop
     at the cut feed.
   - The Phase 3 guard caps every vertical fed move at the op plunge rate,
     whatever its intent. Operator ruling O1 (P29-8 8c) puts the dressup air
     lead (`EntryApproach`) at the op plunge rate too.
   - The modulation mode decides which rule wins: with feed modulation `off`
     the same 3917 descents emit F1500; with `cap_only` they emit F240 [M].
   No rule and no sentry asks for 240 on an air link descent; no sentry asks
   for the cut feed either. This is an operator decision (section 5).
4. Time at stake on R1 op 45: about 4.4 min (9.75 − 5.39) [I], not the
   9.8 min of 0K. R3 fixture: op 44 about 0.1 min, op 45 about 0.6 min [I].
5. The same happens on non-extra-cut links: R3 op 45 (tier 1, finish part)
   has 504 `Linking` vertical descents at 240 [M]. R1 op 45 with max depth
   "off" has none: its finish part makes no `Linking` descent [M].

## 2. The code path of the F word (question 1)

1. `session/compute/max_depth.rs:171` `link_extra_cuts` builds a
   `FinishingLinkStage` with `feed_rate: self.context.feed_rate` and
   `plunge_rate: self.context.plunge_rate` (lines 222-224) and calls
   `relink_fragments_reading` (line 232) [C].
2. `finish/surface_link.rs:1668` emits the hop points as `Linking` at
   `params.feed_rate`. `:1675-1681` calls `push_link_landing`. For a
   `LinkTier::ClearanceHop { landing: Ride }` the landing is
   `feed_to_with_intent(entry, feed_rate, MoveIntent::Linking)` (`:381`);
   for `Plunge` it is `EntryPlunge` at `plunge_rate` (`:383`) [C]. The
   landing kind comes from `landing_at` (`:537-543`): a plunge only when the
   stock above the entry is more than `FLUSH_EPS_MM` = 0.15 mm (`:524`) [C].
3. The planner cost of the hop: `surface_link_time` (`machine/kinematics.rs:1005`)
   feeds every leg, the landing too, at `params.feed_rate`
   (`surface_link.rs:1613-1620`). The retract alternative descends at the
   plunge rate (`retract_link_time`, `kinematics.rs:903`, used at
   `surface_link.rs:1637`) [C].
4. Generation caps every fed move at the per-axis rate
   (`cap_feeds_at_axis_rates`, `kinematics.rs:1298`, called at
   `session/compute.rs:785`). Z max rate is 1500 mm/min
   (`nz_wanaka_wide_r1.toml` line 75-79), so the cut feed 3657 becomes 1500
   on a vertical leg. This is the "commanded 1500" of the sim trace [C, M].
5. After the simulation the modulator runs (`session/compute.rs:2483-2511`,
   `plunge_rate_mm_min: operation.plunge_rate()?`, op 45: 240, fixture line
   1697) through `adaptive_feed_modulate_with_materials`
   (`dressup/feed_modulation.rs:1826`) [C]:
   - `should_skip_modulation` (`:1061-1087`) does not skip `Linking`.
   - The move has no engagement, so `no_engagement_feed` (`:1685-1700`)
     gives `min(commanded, ceiling, reach)`. On a 0.5 mm Z leg the reach is
     about 800 mm/min (binding `KinematicReach`).
   - The Phase 3 guard (`:2048-2059`): `classify_move` returns `Plunge` for
     a descent within 15° of vertical (`machine/kinematic_utilization.rs:84,
     136-159`), so `new_feed = plunge_rate_mm_min` = 240 (binding
     `PlungeRate`). A lift (dz > 0) is `Retract` in `classify_move`
     (`:145-147`), so the guard leaves it at the reach.
6. The G-code emitter writes the F of the modulated IR. The CLI
   `--emit-gcode` reads the modulated toolpath when the modulation is not
   off (CLI help text) [C, M].

## 3. Proof on the G-code and the per-sample data (question 2)

Method: the sim trace gives, per IR move, the intent, the commanded feed
and the removed volume (`extract_trace.py` of 0K). The G-code gives, per
move, the start, the end and F (`moves.py`). IR move m is G-code move
m + 1 (op 45: 785 358 IR moves, 785 359 G-code moves; 0K K10 checked the
alignment). `links.py` takes the fed moves within 15° of vertical and
splits them by part (extra cut: IR move < 249 480, the first finish move in
the semantic trace), direction and intent.

R1 op 45, `cap_only` (project default) [M R1]:

| part | dir | intent | moves | len p50 mm | cmd p50 | F p10/p50/p90 | F = 240 | vol > 0 | vol mm³ | min at F | min at cmd |
|---|---|---|---|---|---|---|---|---|---|---|---|
| extra | down | finishing_cut | 509 | 0.487 | 1515 | 240/240/240 | 508 | 478 | 228.66 | 1.33 | 0.68 |
| extra | down | linking | 3917 | 0.533 | 1500 | 240/240/240 | 3917 | 4 | 0.04 | 9.75 | 5.39 |
| extra | down | entry_plunge | 1417 | 0.757 | 240 | 240/240/240 | 1417 | 9 | 0.59 | 5.63 | 5.63 |
| extra | up | finishing_cut | 492 | 0.501 | 1516 | 765/1142/1515 | 0 | 161 | 3.45 | 0.65 | 0.65 |
| extra | up | linking | 4692 | 0.553 | 1500 | 833/897/1041 | 0 | 0 | 0.00 | 6.74 | 6.74 |
| finish | down | finishing_cut | 554 | 0.557 | 1519 | 240/240/240 | 554 | 554 | 319.43 | 1.65 | 0.80 |
| finish | down | entry_plunge | 314 | 2.560 | 240 | 240/240/240 | 314 | 311 | 61.56 | 3.61 | 3.61 |
| finish | up | finishing_cut | 584 | 0.550 | 1516 | 945/1509/1533 | 0 | 473 | 7.36 | 0.83 | 0.83 |
| finish | up | linking | 313 | 2.555 | 1500 | 1397/1500/1500 | 0 | 0 | 0.00 | 0.97 | 0.97 |

- Every vertical fed descent of the op is at 240, whatever its intent [M].
  That is the plunge guard: the only stage that writes the op plunge rate
  on a `Linking` or `finishing_cut` move [C].
- The lifts: emitted F / at-rest reach `sqrt(a_z · L) · 60` (a_z = 320
  mm/s², fixture line 70-74) is 1.067 / 1.104 / 1.193 (p10/p50/p90), and
  0 of 4685 lifts are under the at-rest reach [M R1-split]. The reach with
  a junction speed above zero is a little higher than the at-rest reach,
  so F is the reach of the move (option (c)). The 0K rebase scales a
  sample by commanded / emitted F; for these moves that ratio does not
  measure a time, because the machine cannot reach 1500 on them.
- The 0K class `plunge` holds these lifts: the sim class is not the
  `classify_move` class (a lift is `Retract` there) [M, C].
- Same moves with `--feed-modulation off` [M MODOFF]: end points equal
  (max difference 0.0 mm); extra `linking` descents F 1500/1500/1500;
  extra `entry_plunge` 240; extra `finishing_cut` descents 1509/1515/1542.

Time model [I]: one trapezoid per move from rest to rest, with the
per-axis acceleration and rate along the move direction (`links.py`). At
240 mm/min the acceleration phase is 0.0125 s, so the time at F is close to
`L / v`. At 1500 mm/min a 0.53 mm leg never reaches the feed; the model then
gives `2 sqrt(L / a)`. The junction speed into a vertical leg after an XY
move is small (junction deviation 0.035 mm), so the model is near the real
time. It is not the summary basis of 0K.

## 4. The rules that touch the move (question 3)

| rule | where | what it wants for a 0.5 mm air descent onto the surface |
|---|---|---|
| B20 / G-LIVELINK Part C | `surface_link.rs:353-385, 526-543`; sentry `--test a_lifted_link_lands_as_an_entry_b20` | ride: `Linking` at the cut feed; plunge feed only over more than 0.15 mm of stock. The sentry pins only the plunge half. |
| Planner cost | `surface_link.rs:1613`, `kinematics.rs:1005` | costs the landing at the cut feed |
| Phase 3 plunge guard | `feed_modulation.rs:51-62, 2030-2059`; sentries `plunge_guard_p3`, `plunge_guard_bandless_p3` | any vertical-dominant fed move at the op plunge rate, "whatever its intent tag says". The sentries use only `ClearingCut` and `EntryPlunge`; none uses `Linking`. |
| O1 (P29-8 8c) | `feeds/entry_rule.rs:391-393, 835-840` | every door plunges at the op plunge rate, the dressup air lead included (`EntryApproach`: R3 op 44 emits its 139 air leads at 682, the op plunge rate [M R3]) |
| 0.5 mm clearance, ruling 2026-11-27 | `toolpath.rs:28-35` | a height rule ("in case we lose a step"). It says nothing about the feed. |

Verdict: the 240 is not a bug of the modulator: the guard does what its
doc says. It is a conflict of rules. B20 and the planner cost treat the air
landing as a ride at the cut feed; the guard and O1 treat every vertical
descent, air too, as a plunge at the op plunge rate. The result depends on
the modulation mode (1500 off, 240 cap-only): a surface-parity gap
(`feedback_surface_number_parity`). The lead or the operator must choose
which rule owns an air descent over machined ground.

## 5. Fix options (question 4)

Option A: keep O1 for every vertical descent (no time saved; makes the
plan honest).
- Change: `push_link_landing` emits the vertical `Ride` landing of a
  clearance hop at `plunge_rate` (a sloped ride keeps the cut feed), and
  `surface_link_time` costs that leg at the plunge rate. The planner then
  picks between a hop and a retract on the time the machine runs.
- Owned files: `crates/rs_cam_core/src/finish/surface_link.rs`,
  `crates/rs_cam_core/src/machine/kinematics.rs`.
- Sentry (new): extend `a_lifted_link_lands_as_an_entry_b20` with an air
  fixture (no stock over the entry): every vertical fed descent of the
  unmodulated path carries the plunge feed. Red today (cut feed), green
  after.
- Moves: the unmodulated (off-mode) feeds of every finish op with hops
  (scallop, unified finish, waterline relinks with a ceiling); the hop /
  retract choice can change, so link counts and the paths can move.

Option B: an air descent over machined ground runs at the cut feed (an
exception to O1; needs an operator ruling).
- Change: the guard in `adaptive_feed_modulate_with_materials`
  (`feed_modulation.rs:2048`) skips `MoveIntent::Linking`. The landing that
  B20 calls a plunge is already `EntryPlunge` at the plunge feed.
- Owned file: `crates/rs_cam_core/src/dressup/feed_modulation.rs`.
- Sentry (new, in `tests/plunge_guard_p3.rs`): a vertical `Linking`
  descent with no engagement keeps `min(commanded, reach)` with binding
  `KinematicReach`, and an untagged `ClearingCut` descent still binds
  `PlungeRate`. Red today (240, `PlungeRate`), green after.
- Moves: only modulated feeds. `cli smoke` fingerprints run with no
  modulation, so they do not move [C, CLI help]. The `re_times(CutKind::Link)`
  answer stays `false` (mixed intents).
- Risk: R3 op 45 has 328 of 504 `Linking` descents that remove stock
  (1.04 mm³ in total) [M R3]; the guard is their only plunge-rate cap.
  A 0.15 mm skim at the cut feed on a ball end is the B20 design limit.
- Saving [I]: R1 op 45 about 4.4 min (9.75 → 5.39); R3 op 44 about 0.1 min
  (6.58 → 6.48: its plunge rate 682 is near the reach); R3 op 45 about
  0.6 min (finish 1.34 → 0.72, extra 0.04 → 0.02).

Recommendation: ask the operator. Option A obeys O1 and the guard; option
B obeys B20. Either option removes the mode dependency only for these
moves (see open point 1).

## 6. Open points

1. With `--feed-modulation off`, vertical `finishing_cut` descents INTO
   stock run at the axis rate, not the plunge rate: R1 op 45 finish part,
   554 descents, all remove stock (319.4 mm³), F 1510/1519/1543, depth up to
   1.80 mm (p90 1.26) [M MODOFF]. The plunge rate applies only through the
   modulator. The guard doc says it must not get a runtime dial; the
   modulation mode acts as one. This is outside the question and is
   possibly a safety point.
2. 1417 extra-cut `EntryPlunge` landings of R1 op 45 remove 0.59 mm³ in
   total (9 with volume) [M R1]: `landing_at` calls them plunges into stock,
   the simulation finds almost none. They run at 240 by O1, 5.63 min.
3. The header that the brief quotes ("air leads run up to 1500 mm/min, the
   stated plunge feed is 1702 mm/min") belongs to op 24 "Outline profile
   with tabs" (`job_b_T5.nc` line 785 370), not to op 45. Op 45 prints
   "feeds run 240 to 3657 mm/min" (`job.nc` line 28 475) [M].
4. R3 `job_b_T43.nc` line 526 141 prints "(ramp entries run up to 3657
   mm/min, the stated ramp feed is 240 mm/min)" under "Finish tier 1
   scallop [R1.0]". Not looked at.
5. The 0K rebase factor of 4.1 for the link plunges is an artefact of the
   mixed population and of the commanded / emitted scale on reach-limited
   lifts. The E1 link minutes of 0K need a fresh basis.

## 7. Commands

Binary: the frozen CLI `/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_fix`
(current tree, built 2026-12-20 12:55). `$P` = this report's folder
`planning/multitool_2026-11-26/air_plunge_feed_2026-12-20/`; `$K` =
`planning/multitool_2026-11-26/extra_cut_air_0k/`. Output under
`~/.cache/rs_cam_wide/plungefeed/` (deleted after the numbers).

- R1: `rs_cam_cli_fix project planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r1.toml --setup "3 Front" --output-dir cap --summary --memory-limit 16GiB --sim-artifact --emit-gcode cap/job.nc` (1:49 wall, 3.0 GiB RSS); then in `cap/`:
  `python3 $K/extract_trace.py simulation.json 45 op45.npz` (2 022 431 samples);
  `python3 $P/moves.py job_by_tool/job_b_T5.nc 6 785366 g45.npz` (785 359 moves);
  `python3 $P/links.py op45.npz g45.npz 249480 240` (the table of section 3).
  M0 = 249 480: `move_start` of the first `semantic_trace` item of
  `tp_45_Finish_one_tier_scallop__R1_0_.json`.
- R1-split (lift reach ratio, 0K class counts): one-off `python3` on the
  same arrays: lifts F / `sqrt(320 · L) · 60`; the 0K class
  (`in_transit_span`, `kin = plunge`, `is_cutting`, intent `linking`) = 8601
  moves = 3916 in the 15° cone downward + 4685 upward.
- OFF (max depth "off"): `sed 's/^max_depth_of_cut = "auto"$/max_depth_of_cut = "off"/'` of the R1 file (1 line), same CLI flags, output `off/`; `extract_trace.py ... 45`, `moves.py job_by_tool/job_b_T5.nc 6 535886`, `links.py op45.npz g45.npz 0 240`: finish part `linking` fed 672 moves, 0 vertical down, 313 vertical up; `entry_plunge` 314 down, 311 with volume.
- MODOFF: the R1 run with `--feed-modulation off` and no `--sim-artifact`, output `modoff/`; `moves.py modoff/job_by_tool/job_b_T5.nc 6 785366 modoff/g45.npz`; one-off `python3` compare against `cap/g45.npz` with the intents of `cap/` (end points equal, max difference 0.0).
- R3: `rs_cam_cli_fix project planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r3_r1_auto.toml --setup "3 Front" ... --sim-artifact --emit-gcode r3/job.nc`; `extract_trace.py simulation.json 44 op44.npz` and `... 45 op45.npz`; `moves.py job_by_tool/job_b_T43.nc 6 526137 g44.npz`; `moves.py job_by_tool/job_c_T5.nc 6 375701 g45.npz`; `links.py op44.npz g44.npz 340557 682`; `links.py op45.npz g45.npz 299 240` (plunge rates: R3 file lines 1692 and 1768).

R3 rows quoted above [M R3]:

| op | part | dir | intent | moves | F p50 | vol > 0 | vol mm³ | min at F | min at cmd |
|---|---|---|---|---|---|---|---|---|---|
| 44 | extra | down | linking | 4648 | 682 | 1 | 0.00 | 6.58 | 6.48 |
| 44 | extra | up | linking | 5859 | 893 | 33 | 0.03 | 8.79 | 8.79 |
| 44 | finish | down | entry_approach | 139 | 682 | 0 | 0.00 | 0.45 | 0.45 |
| 45 | extra | down | linking | 14 | 240 | 0 | 0.00 | 0.04 | 0.02 |
| 45 | finish | down | linking | 504 | 240 | 328 | 1.04 | 1.34 | 0.72 |
| 45 | finish | up | linking | 1060 | 926 | 0 | 0.00 | 1.67 | 1.67 |
