# Entry feeds in the plan: Stage 2 report (2026-12-20)

Design: `entry_feeds_in_plan_design_2026-12-20.md`, section 3 "Stage 2" and
section 4. Base: Stage 1 (uncommitted, `feeds/entry_rule.rs`).
Status: implemented, not committed. Two gate tests are red; section 5
gives the cause of each. No stop rule of section 5 of the design fired.

## 1. Diff by path

### `crates/rs_cam_core/src/session/compute.rs` (+17 / -4)

- `JobPhases::run_stages`: after `max_depth_steps` and before
  `cap_feeds_at_axis_rates`, one call:
  `EntryFeedRule::of_op(&self.inputs.operation)`; with `Ok(rule)`,
  `rule.apply(&mut annotated.toolpath)`. With `Err(NoPlungeRate)` the stage
  does not run and writes no finding. No `ReconcileSet` channel.
- `run_stages` is the one stage list of `execute_job` and
  `fresh_twin_cycle_time`, so both read the stage.
- The P20c comment names the rule as the last stage that writes a feed.

### `crates/rs_cam_core/src/dressup/mod.rs` (doc only)

- `RestEntryRamp::feed_rate`: the cut feed is a draft feed; the generation
  stage lowers the laps to the ramp feed of the op.

### `crates/rs_cam_core/tests/every_op_keeps_its_toolpath_g_opgolden.rs`

- New sentry `every_arm_obeys_the_entry_feed_rule` (section 4 of the
  design). It runs every arm of the file's arm table through the same
  session path (new helper `case_ready`; `run` now calls it, with no change
  of behaviour).
- For each fed move `i > 0` of each arm with a rule:
  1. `feed <= EntryFeedRule::of_op_for_tests(op).limit(..) + 1e-9`;
  2. a check that does not read `limit`: a straight vertical descent (no
     XY travel), any intent but `Drilling`, runs at or below the plunge
     rate; an `EntryRamp` or `EntryHelix` move runs at or below the higher
     of the two rule feeds.
- Non-vacuity: some move has a limit, some move binds `RampFeed`, some
  fed vertical descent exists.
- With `RS_CAM_OPGOLDEN_DUMP_GCODE=<dir>` the sentry writes
  `<dir>/<op>__<arm>.moves.tsv` (the rule, then each target, move type,
  feed and intent). The golden diff script reads it.
- Header: a bless log line for this stage and a section for the sentry.

### `crates/rs_cam_core/tests/fixtures/op_golden_g_opgolden.toml`

- Field-only bless: `moves_hash` of 27 arms and `gcode_hash` of 41 arms
  (68 fields). No other field. Section 3.

### `planning/multitool_2026-11-26/entry_feeds_stage2/` (new)

- `diff_golden.py`: the golden diff proof (section 3), and its output
  `diff_golden_output.txt`.
- `r1_minutes.py`: the R1 minutes table (section 6), and its output
  `r1_minutes_output.md`.

## 2. Where the code differs from the design

1. The session folder file says "a new stage goes in `session/compute/`,
   not in `session/compute.rs`". The stage is one call to
   `EntryFeedRule::apply` (the logic is in `feeds/entry_rule.rs`), and the
   design puts the call in `run_stages`. I did not add a file.
2. The sentry has a second check that does not read `limit` (section 1).
   Reason: with only check 1, injection I3 stays green, because the sentry
   and the stage read the same `limit` (section 4).
3. The design says "the new sentry file"; section 4 of the design puts
   the test in `every_op_keeps_its_toolpath_g_opgolden.rs`. I followed
   section 4.

## 3. Golden diff

Method: `RS_CAM_OPGOLDEN_DUMP_GCODE` dumps (programs and moves) of all 89
arms before the stage (sentry written, stage absent) and after. Then
`diff_golden.py BEFORE AFTER GOLDEN_BEFORE GOLDEN_AFTER`. It asserts:

- the same file set; per arm the same rule, the same move count, each
  target, intent and move type (feed field removed) equal;
- each changed move feed is lower and equals the plunge or ramp feed of
  the rule;
- per program the same count of motion lines, each line equal with the F
  word removed, each changed modal F lower and equal to a rule feed (a
  rest arm also exports its prior Pocket or Adaptive3d, so their rule
  feeds count too);
- in the golden TOML only `moves_hash` and `gcode_hash` changed.

Result: `PASS: only F values changed; each changed F went down to a rule
feed`. Full output: `entry_feeds_stage2/diff_golden_output.txt`. Summary:

Arms whose moves moved (lowered moves, by intent; rule plunge/ramp):

| arm | lowered | intent | rule |
|---|---|---|---|
| adaptive3d/by_area_helix_cp | 8 | Linking | 500/500 |
| adaptive3d/fresh | 8 | Linking | 500/500 |
| adaptive3d/ramp_geodesic | 4 | Linking | 500/500 |
| adaptive/each_face | 333 | EntryHelix | 500/500 |
| adaptive/fresh | 123 | EntryHelix | 500/500 |
| drop_cutter/regions_hookup_rest | 16 | EntryRamp | 500/500 |
| pencil/rest | 887 | EntryRamp | 400/400 |
| pencil/rest_depth_rest | 1434 | EntryRamp 1433, Linking 1 | 400/400 |
| pocket/each_face | 30 | EntryRamp | 500/500 |
| pocket/each_face_flipped | 22 | EntryRamp | 500/500 |
| pocket/extend_open | 16 | EntryRamp | 500/500 |
| pocket/fresh | 16 | EntryRamp | 500/500 |
| pocket/zigzag | 36 | EntryRamp | 500/500 |
| profile/each_face | 12 | EntryRamp | 500/500 |
| profile/fresh | 6 | EntryRamp | 500/500 |
| profile/inside | 6 | EntryRamp | 500/500 |
| profile/on_closed | 6 | EntryRamp | 500/500 |
| profile/on_open | 18 | EntryRamp | 500/500 |
| scallop/iso_field_rest | 68 | EntryRamp | 500/500 |
| scallop/regions_rest | 36 | EntryRamp | 500/500 |
| scallop/rest | 64 | EntryRamp | 500/500 |
| steep_shallow/rest | 138 | EntryRamp | 500/500 |
| steep_shallow/rest_hookup | 40 | EntryRamp | 500/500 |
| steep_shallow/rest_regions | 494 | EntryRamp | 500/500 |
| unified_finish/claims | 1 | Linking | 500/500 |
| unified_finish/claims_rest_clip | 5192 | EntryRamp | 500/500 |
| unified_finish/fresh | 1 | Linking | 500/500 |
| unified_finish/no_c2_no_hookup | 1 | Linking | 500/500 |
| unified_finish/rest | 176 | EntryRamp | 500/500 |
| zigzag/each_face | 72 | EntryRamp | 500/500 |
| zigzag/fresh | 36 | EntryRamp | 500/500 |

31 arms. These are the 31 arms that the sentry named red before the stage.
13 more arms change only their program (`gcode_hash`): the rest arms
`adaptive3d`, `adaptive`, `bore`, `chamfer`, `drill`, `drop_cutter`, `face`,
`pocket`, `profile`, `project_curve`, `trace`, `waterline`, `zigzag`
(each exports its prior op, whose ramps moved). 52 comment lines leave the
programs: the `export.feed_above_stated` warning header and the "ramp
entries run up to .." line. No comment line is new.

Against the expected set of the design (Stage 2, "Goldens that move"):

- lap ladder arms: `pencil/rest`, `scallop/rest`, `scallop/iso_field_rest`,
  `scallop/regions_rest`, `unified_finish/rest`, `steep_shallow/rest*`:
  all moved, as expected.
- feedopt arms: `pocket/*` moved, as expected. `face/fresh` did NOT move
  (its program has no F change) [NV why: the fixture face ramp maybe
  stays at or below 500 before the stage].
- vertical fed descent arms: `adaptive3d/{fresh,by_area_helix_cp,
  ramp_geodesic}` (vertical `Linking` at 1500), `unified_finish/{claims,
  fresh,no_c2_no_hookup}` (one vertical `Linking` at 1000),
  `pencil/rest_depth_rest` (one).
- Not named by the design: `adaptive/{fresh,each_face}` (feedopt helix up
  to 3000), `profile/*` and `zigzag/{fresh,each_face}` (ramps at 1000),
  `drop_cutter/regions_hookup_rest`, `unified_finish/claims_rest_clip`,
  `pencil/rest_depth_rest` (lap ladder).
- Count: 31 arms with moves, 44 with a program change, of 89.

Known rows: before the stage the golden test was red with 36 known rows
(fields of `pencil/rest` and of `unified_finish/{claims,fresh,
no_c2_no_hookup,rest}`; counts and lengths move, so they are geometry,
not owned here). After the stage the same 36 (arm, field) pairs are red
and no other. I did not bless them. Four of them also hold this stage's F
change now: `pencil/rest moves_hash` and the `moves_hash` and
`gcode_hash` of `unified_finish/{claims,fresh,no_c2_no_hookup}`.

## 4. Sentry and injections

| run | result |
|---|---|
| sentry on the code before the stage | red: "31 arms run a fed move above the entry feed rule" |
| sentry after the stage | green (1 passed) |
| I1: the `apply` call in `run_stages` removed | red: 31 arms |
| I2: `limit` ramp arm returns `plunge()` only (`entry_rule.rs`) | red: "no arm has a ramp or helix entry" (non-vacuity) |
| I3: `Linking` exempt (with `Drilling`) in `limit` | red: 6 arms ("vertical Linking F 1500 above the plunge rate 500"); before the independent check of section 2 item 2 it was green |

I4, I5, I6 belong to Stages 3, 5 and 1. Each injection was a temporary
edit; I restored each file from a copy outside the repository and `cmp`
showed it equal to the copy.

## 5. Gates (each through `scripts/cargo_lane.sh`, in `timeout`)

| gate | result |
|---|---|
| sentry `every_arm_obeys_the_entry_feed_rule` | `test result: ... 1 passed` (in the file run below) |
| `--test every_op_keeps_its_toolpath_g_opgolden` | `test result: FAILED. 1 passed; 1 failed` — the golden test fails on the 36 known rows only (same set as before the stage, section 3) |
| `--test transform_provenance_fingerprints` | `test result: FAILED. 1 passed; 2 failed` — NOT caused by this stage (below) |
| `--test a_job_with_each_finding_exports_and_names_it_k6` | `test result: FAILED. 2 passed; 1 failed` — caused by this stage (below) |
| `--test feed_modulation_is_a_project_switch_p31` | `test result: ok. 4 passed; 0 failed` |
| `--test a_lifted_link_lands_as_an_entry_b20` | `test result: ok. 2 passed; 0 failed` |
| `--test one_entry_rule_two_emitters_p29_8` | `test result: ok. 6 passed; 0 failed` |
| core `--lib entry_rule` | `test result: ok. 15 passed; 0 failed` |
| viz `--lib` (`-j 2 -- --test-threads 2`) | `test result: ok. 774 passed; 0 failed; 2 ignored` |
| `-p rs_cam_mcp` | `test result: ok. 43 passed; 0 failed` and `ok. 0 passed` (doc) |
| `-p rs_cam_cli` | 23 binaries, each `test result: ok.` (lib 88 passed) |
| workspace clippy (root "Full lint") | clean: no warning, no error |
| `rustfmt --edition 2024 --check` of `compute.rs`, `dressup/mod.rs`, the opgolden test | clean; `git status` after showed no other file changed |

`transform_provenance_fingerprints`: `three_pass` (42, ..) against pin
(41, ..) and `arc_raster` (65, ..) against (62, ..): move counts, so
geometry. The test does not call the session (it builds the dressups
itself). With the stage call removed (I1) the same two tests fail with the
same numbers, so the cause is in the tree before this stage (peer edits,
Stage 1 or HEAD). The lead has the HEAD baseline.

`a_job_with_each_finding_exports_and_names_it_k6`, test
`a_ramp_that_rubs_is_red_in_the_drawer_and_writes_no_export_warning_k6`
(line ~411). The pinned warning text loses its ramp clause, because the
ramp now runs at the ramp feed. This is the intended effect (open point 4).
The test file is not mine; I did not change it. Pin to move:

- old: `Toolpath 'Inverted': runs up to 1342 mm/min, the stated feed is 1000 mm/min (4 of 16 cutting moves above); ramp entries run up to 1003 mm/min, the stated ramp feed is 500 mm/min; set by feed optimisation`
- new: `Toolpath 'Inverted': runs up to 1342 mm/min, the stated feed is 1000 mm/min (4 of 16 cutting moves above); set by feed optimisation`
- why: the generation stage lowers the feedopt ramp (1003) to the ramp
  feed (500). The comment above the assertion ("sets 4 of the 16 cutting
  moves and the ramp above their stated feeds") must also change.

## 6. R1 minutes (setup "3 Front")

Before: `rs_cam_cli_fix` (frozen, 12:55). After:
`/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_stage2` (release
build of this tree). Command: `project planning/fixtures/nz_wanaka_wide/nz_wanaka_wide_r1.toml --setup "3 Front" --output-dir <out> --summary --memory-limit 16GiB --feed-modulation <mode>`;
one CLI at a time, 20 GB free memory before each start, output under
`~/.cache/rs_cam_wide/entryfeeds/` (deleted). `total_runtime_s` of
`summary.json`; `r1_minutes.py` asserts equal move counts per toolpath.

| mode | before min | after min | delta min |
|---|---|---|---|
| cap_only | 244.24 | 244.24 | +0.00 (14654.19240513681 s on both sides, bit for bit) |
| off | 236.02 | 244.24 | +8.22 (all in op 45 "Finish one tier scallop (R1.0)": 194.29 to 202.51) |

Stop rule 3 (cap_only grows) did not fire. In `off` the export now obeys
O1 and ramp rule, and its time equals the cap_only time. The +8.22 min of
op 45 in `off` is the cost of the plunge-class descents that ran above the
plunge rate before. I did not split it by intent.
Wall and RSS: 102 s / 3.0 GiB, 86 s / 2.8 GiB, 113 s / 3.0 GiB, 102 s /
2.8 GiB (before cap, before off, after cap, after off).

## 7. Breaks

None in an API. Product behaviour: every generated toolpath (all
surfaces: GUI, MCP, CLI) now carries ramp, helix and lap-ladder feeds at
or below the ramp feed, and every fed descent of the plunge class at or
below the plunge rate, in every modulation mode. The
`export.feed_above_stated` warning loses its ramp clause where the ramps
were the cause.

## 8. Open points

1. The K6 pin (section 5) needs the lead: change the text, or rule
   against the design.
2. `transform_provenance_fingerprints` is red without this stage; the lead
   must find the owner (HEAD, Stage 1 or a peer edit).
3. Four known golden fields (section 3) hold this stage's F change and the
   known geometry change. Whoever blesses the known rows takes both.
4. `face/fresh` did not move although the design expected it [NV].
5. R3 was not timed (the brief named R1 only).
6. No advisor tool was available in this session; I made no advisor call.

Lead ruling (after the report): the K6 pin moved to the new text (comment changed with it, every other assertion kept). Red before (`FAILED. 2 passed; 1 failed`, line 411), green after (`ok. 3 passed; 0 failed`); P31 rerun `ok. 4 passed; 0 failed`. Open point 1 is closed.
