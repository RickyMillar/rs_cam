# Entry feeds: the P23d red (2026-12-20)

Status: STOPPED with no code change. The red is not a raise. It is the
smoothing effect that lead ruling 2 of Stage 4 accepted (option 1). The
test pins an accidental value. The lead decides the test edit.

## 1. The failure

`--test a_pocket_feeds_its_slot_first_ring_unlifted_p23d`,
`the_first_ring_of_each_level_runs_at_the_unlifted_feed_with_the_cap_p23d`,
line 152: "z -1.5: a later ring runs above the slot feed: 900".

The assertion is `feed > slot + 1.0`. The slot feed is
1000 / 1.0607 = 942.8 mm/min. The feed 900 is BELOW the slot feed. The
message prints the claim that failed, not the direction of the error. The
move is lowered, not raised.

## 2. The fixture numbers (printed by a dump of the session result)

Pocket, `fixture_op`: feed 1000, plunge 500, `ramp_feed_rate: None` (so the
rule ramp feed is the plunge feed, 500), `entry_style: Ramp`,
`feed_optimization: true`, `feed_ramp_rate: 200.0` (mm/min per mm).

## 3. The moves that changed

A temporary dump test (deleted) wrote every move of the session result.
Bisect: the entry limit call in `dressup/feedopt.rs` (the Stage 4 call
site, before `smooth_feed_rates`) disabled, dump again, file restored by
`command cp -f`, `cmp` equal.

| Move | Intent | Length | Stage 4 call off | Tree now |
|---|---|---|---|---|
| 77 (z -1.5) | `ClearingCut`, first cut of the innermost ring (+-1 mm) | 2.0 mm | 1100.04 | 900.0 |
| 160 (z -3.0) | the same ring on level 2 | 2.0 mm | 1100.04 | 900.0 |

No other move differs. Each of the two moves follows an `EntryRamp` at 500.

Cause: Stage 4 lowers the ramp to the rule feed (500) BEFORE the smoothing.
The forward smoothing pass limits the next move to
500 + 200 x 2.0 = 900. Before Stage 4, feedopt lifted the ramp, the
smoothing held move 77 at 1100.04, and the generation stage then lowered
the ramp alone (a step from 500 to 1100 in one move).

## 4. Defect or accidental pin

Not a defect:

- The feed goes DOWN (1100.04 -> 900), below the op feed and the slot feed.
  No move runs above any cap. The first rings still carry exactly 942.8 and
  their cap.
- It is the effect that the Stage 4 report section 5 names ("the cuts after
  a helix rise from 500 by `ramp_rate` x distance") and that lead ruling 2
  accepted. The K6 pin moved for the same reason (ruling 3: "one cut after
  the ramp stays under the stated 1000 mm/min").
- The test's own comment (lines 150-151) says the feed optimisation "may
  move a free feed". Its claim is that a later ring is not held at the slot
  feed (no cap). The bound `feed > slot + 1.0` holds only while the
  smoothing never lowers a short cut after an entry. The innermost ring has
  2 mm sides, so the smoothing reaches it.

A fix "at the owner" that keeps the test unedited must stop the smoothing
from holding the cut after an entry near the entry feed. That reverses
ruling 2 (option 1), and moves K6 and the `adaptive/*` golden rows back.
That is a lead decision, so I made no change.

## 5. A proposal for the lead (not done)

Edit the later-ring check of the P23d test (lines 149-157). Keep
`m.feed_cap == None` on each cut. Replace the per-move bound by a per-ring
claim, for example: each later ring has at least one cut above
`slot + 1.0`, and a cut at or below the slot feed only right after an
entry (the smoothing climb). Or: the fixture sets
`feed_optimization: false` for claim 1 and moves the feed optimisation
claim to a separate check. Both keep the P23d claim (no cap and no slot
feed on a later ring).

## 6. Test results

| Command | Result |
|---|---|
| `--test a_pocket_feeds_its_slot_first_ring_unlifted_p23d` (tree as found) | `test result: FAILED. 2 passed; 1 failed` (line 152, as in the brief) |
| temporary dump test, tree as found | `test result: ok. 1 passed` |
| temporary dump test, Stage 4 call off | `test result: ok. 1 passed` |

The other gates of the brief (entry-feed sentries, K6, P31, op golden, lib
`feedopt` and `entry_rule`, clippy, rustfmt) did not run: no source file
changed.

## 7. Files

- Changed: none under `crates/`. `dressup/feedopt.rs` was edited for the
  bisect and restored (`cmp` equal to the copy taken before the edit).
- New and deleted: `crates/rs_cam_core/tests/zz_tmp_p23d_dump.rs`.
- New: this report.
- Dumps: `/tmp/claude-1001/s/949112028092/scratchpad/p23d/now.txt`,
  `/tmp/claude-1001/s/949112028092/scratchpad/p23d/no_feedopt_limit.txt`.

## 8. Breaks

None.

## 9. Open points

- The lead rules: edit the P23d test (section 5), or reverse ruling 2.
- `crates/rs_cam_core/tests/tmp_seedring_red_probe.rs` is an untracked file
  of another session. I did not touch it.

## 10. Lead ruling: option 1 with a derived window (test edit only)

File changed: `crates/rs_cam_core/tests/a_pocket_feeds_its_slot_first_ring_unlifted_p23d.rs`
(the test only; no source file changed).

What changed:

- `passes` now returns `Cut { mv, after_entry }`. `after_entry` holds the
  intent of the last `EntryRamp`/`EntryPlunge` of the pass and the path
  length (mm) from the end of that entry to the end of the cut. A rapid
  ends the pass and clears it.
- New `climb_window_mm(slot, entry_feed, feed_ramp_rate)` =
  `(slot - entry_feed) / feed_ramp_rate`. Its doc cites lead ruling 2 of
  Stage 4 and this report.
- Claim 1, later rings: each cut has `feed_cap == None`; each later ring
  has at least one cut above `slot + 1.0`; a cut at or below `slot + 1.0`
  must follow an entry, lie at most the window from it, and run at or above
  `entry_feed + feed_ramp_rate * dist - 1.0`.
- The numbers are derived, not typed: `entry_feed` is
  `EntryFeedRule::of_op_for_tests(&op)` (`ramp_mm_min()` for `EntryRamp`,
  `plunge().mm_min()` for `EntryPlunge`); `feed_ramp_rate` is
  `session.toolpath_configs()[0].dressups.feed_ramp_rate`. In this fixture:
  entry feed 500, rate 200, window 2.214 mm; the cut at 2.0 mm runs at 900,
  the climb bound is 900.
- The module doc of claim 1 names the exception.

Injections (in `dressup/feedopt.rs`, the last pass; restored by
`command cp -f`, `cmp` equal after each):

| Injection | Result |
|---|---|
| 1: every uncapped `ClearingCut` capped at `slot - 10` (932.8) | FAILED, `1 passed; 2 failed`: line 182 "z -1.5: a later ring has no cut above the slot feed 942.8090415820634" (claim 4 test also red: "no cut runs below the op feed: Some(932.8..)") |
| 2: the uncapped cut that ends at (-1, -1) set to 600 | FAILED, `2 passed; 1 failed`: line 209 "z -1.5: a later ring cut runs at 600, not above the slot feed 942.809.., 6 mm after the entry (window 2.214045207910317 mm)" |

Gates on the restored tree:

| Command | Result |
|---|---|
| `--test a_pocket_feeds_its_slot_first_ring_unlifted_p23d` | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| `--test a_job_with_each_finding_exports_and_names_it_k6` | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| `--test feedopt_caps_plunges_g_feedoptplunge` | `test result: ok. 3 passed; 0 failed; 0 ignored` |
| `clippy -p rs_cam_core --all-targets --features heavy-tests,research,test-support -- -D warnings` | BLOCKED: exit 101, the lib does not compile under clippy: `print_stderr` on a temporary `eprintln!("RETRYDBG ..")` at `crates/rs_cam_core/src/adaptive3d/clearing.rs:4344` (another session's file, marked temporary). The test file was not linted. |
| `rustfmt --edition 2024 --check` on the test file | clean |

Open point: re-run the clippy gate when the other session removes its
`RETRYDBG` line.
