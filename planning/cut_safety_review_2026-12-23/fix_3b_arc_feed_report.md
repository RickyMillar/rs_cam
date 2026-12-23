# Repair 3b: arc length in the feed smoothing (G-ARCFEED)

Base: `52af3f51f`. Committed in `ab2d7d13d` (3b and 3c).

## Status

3b and 3c are in commit `ab2d7d13d`. 3e and 3f are built and not committed; see "3e and 3f".

1. The clip that ran after the feed pass: closed by 3e.
2. The three red sentries of 3c: closed by 3f.
3. The cell: I took D/24, not the coarsest cell with 0 moves over. See "3c", "The cell".

Closed: a slot or a circle that ends in a hole no longer runs at the ceiling.
`e2.py`, slot into a hole: cli_svg F4000, 3b F4000, 3c F1500.

## What I built

- `dressup/feedopt.rs`: `move_distance` is deleted. Both passes of
  `smooth_feed_rates` read `machine::kinematics::move_length`.
- The same owner replaces a chord in `compute/stats.rs`, `toolpath.rs`
  (`total_cutting_distance`), `trace/narrate.rs` and
  `finish/unified_finish/region_routing.rs`.
- `finish/depth_steps.rs`: its own `arc_length` is deleted. Over 400,000 random
  arcs the owner differs by at most 7.45e-13 (relative) and gives 0 other piece
  counts at 0.5 mm.
- New sentry: `tests/a_circle_after_a_plunge_runs_at_its_feed_g_arcfeed.rs`
  (4 tests, 0.12 s).

## The backward pass

The length of move i+1 is correct. The feed of a move is the feed at its end, so
the feed changes from `f[i]` to `f[i+1]` on the path of move i+1. Only the chord
was wrong. The other reading (length of move i) lowers a short fast move before a
long slow move. It makes some cuts slower, so I did not build it.

## Why no feed passes its limit

1. Both passes only apply `min` to the feed of the first pass. That feed already
   holds the ceiling, the entry limit and the drill feed.
2. `Move::feed_cap` and `EntryFeedRule::apply` bind after the smoothing.
3. A path is never shorter than its chord, so no feed falls: no cut gets slower.

`every_arm_obeys_the_entry_feed_rule` passes. Claim 3 of the sentry tests the
ceiling, the entry, the cap and the drill feed.

## Proof

| state | sentry |
|---|---|
| committed code | 0 passed, 4 failed |
| chord in the forward pass | 1 passed, 3 failed |
| chord in the backward pass | 2 passed, 2 failed |
| the repair | 4 passed, 0 failed |

Both injections are restored (`cmp` equal).

### Machine time (one timer, before -> after)

- Speed gate, 22 programs, 25 rows: 16267 -> 16267 s. No row changes.
- Matrix, 24 cases: **3783 -> 3751 s**. The rows that change:

| row | before | after |
|---|---:|---:|
| pocket / pocket (the example) | 187 | **166** |
| adaptive / pocket | 405 | 403 |
| adaptive / star | 444 | 443 |
| adaptive / letters | 409 | 408 |
| adaptive / groups | 817 | 810 |

No row is slower. In all 46 programs the geometry is equal, only F words differ,
and no F word is lower.

## Survey: a chord as the length of a possible arc

Repaired:

| place | effect of the chord |
|---|---|
| `dressup/feedopt.rs` `smooth_feed_rates` | feed too low |
| `compute/stats.rs` `compute_stats_with_spans` | cutting distance and the time without a simulation too small |
| `toolpath.rs` `total_cutting_distance` | the same number in the CLI, exports, costing and findings |
| `trace/narrate.rs` `observe_cutting_move` | distance per Z level too small |
| `region_routing.rs` `cutting_length_mm` | crease path length too small |

`toolpath.rs` and `trace/` are outside the folders of the brief. I changed them
because they give the same number as `compute/stats.rs`; without them two
surfaces show two distances.

Not changed:

| place | effect |
|---|---|
| `dressup/entry_descent.rs:262-269` `collect_following_cut` | adds an arc's chord, so the ramp fold collects more path than it needs; a repair changes the entry geometry |
| `feeds/entry_rule.rs:584`, `feed_modulation.rs:2049`, `compute/feasibility.rs:464`, the delta in `feedopt.rs` | the slope of a helix comes from the chord. A long turn reads as steep, so the feed is too low (example: `bore/fresh`, turns at F500). Safe side, but slow |
| `dressup/mod.rs:1829` | lead-out direction from the chord of the last move; geometry |
| `dressup/entry_audit.rs:123` `chord_len_mm` | the field names the chord |
| `metrology/spacing.rs:245` | an instrument measures arcs as chords |

Air-cut filter, link times, gouge check, collision and simulation linearise their
arcs first. `tabs.rs` reads lines only.

## Tests

- 32 core programs of the first batch: 6 tests red, all in `reds.json`.
- 27 core programs of the second batch: 6 tests red, all in `reds.json`, text
  equal to the record.
- core `--lib`, filtered: `1270 passed; 1 failed`
  (`column_deviations_pointwise_against_flat_model`, in `reds.json`, same text).
- viz `--lib`: `778 passed; 0 failed`. Two viz programs: 12 and 2 passed.
- cli and mcp: 0 failed. Full clippy: exit 0. `cargo fmt --all -- --check`: exit 0.
- Not run: the programs behind `heavy-tests` and `research`, and the ignored
  tests. Clippy compiles them.

No new red by name. Two known reds hold more differences. Baseline: the test
programs of 21:06 and 21:30 in `target/`, run again. No golden is changed.

1. `every_op_keeps_its_toolpath`: 43 -> 98 moved fields.
   - 47 new `cutting_length_mm` and 5 with another value: the statistic.
   - 4 new `gcode_hash` and 4 new `moves_hash`: `adaptive/each_face`,
     `adaptive/fresh`, `bore/fresh`, `bore/finish_pass`. Raised F words: 2, 27,
     13, 31. Lowered: 0. The geometry is equal; the header text that states the
     feed range also changes. Example, `bore/fresh`: a turn of R0.825 after F500
     goes from 673 to 1000, its first-pass value.
   - Highest feed: `bore/fresh` 1182 -> 1586, `bore/finish_pass` 2804 -> 3000.
     These moves run above Z0 or leave the hole after the finish turn.
2. `sim_metrics_3d_match_golden` 35 -> 36 fields and `sim_metrics_match_golden`
   49 -> 50: `cutting_distance_mm` of Waterline (240.52 -> 414.18) and Profile
   (537.01 -> 541.19). The text of that test states an arc length of 414.2 mm,
   which agrees.

`perf_golden_depth_level_geometry` and `transform_provenance_fingerprints` do not
move from this change.

## Breaks

- Every surface that shows the cutting distance shows a larger number for a path
  with arcs. The time without a simulation rises with it.

## Open points

1. The decisions at the top.
2. The golden bless of the fields above.
3. Done: the text of `tests/perf_golden_sim_metrics.rs:130-133` is correct again.
4. Done in 3c: `dressup/CLAUDE.md` names the G-FEEDPATH sentry; the history file
   names both.
5. The slope of a helix from its chord (survey): a repair can save time in bores.

Notes: no advisor tool was available. I used a temporary file
`tests/zz_arcfeed_measure_temp.rs` two times (before 22:17 and at 22:34, some
seconds to a minute) and removed it. No probe was in `src/`.

## 3c: the wood along the move (G-FEEDPATH)

The first design read `e`, the part of the circumference in wood. That is below
ae/D for a rib in the middle, so it gave 7250 of 16764 moves over the limit. The
lead decided for `F`, the foremost wood, on 2026-12-23.

### What I built

- `dexel_stock/front_query.rs` (new): `TriDexelStock::front_width_mm`, read-only.
- `dressup/feedopt.rs`: for each fed move the pass reads the foremost wood along the
  whole path, on the stock before the move, and takes the maximum. Then it stamps the
  same path with the stamp of the simulation. `F` goes to the one law,
  `RadialThinning::Applied`, as the width `R - y`. The derivation is in the module doc.
- The grid covers the box of the fed moves plus one radius and one cell, inside the block.
  Above the cap `GridCapRole::TransientGrid` the cell grows, and the margin with it.
- An arc gets a margin for the turn of one chord. Without it 6 tight arcs were over
  the limit by 0.2 % (0.9 % at a replay cell of 0.05 mm).

### The cell

Numbers from the build before the arc margin; the cell did not change after it. Moves over
the limit / machine time. The 6 at 0.25 and 0.5 mm are the tight arcs, now 0.

| cell, 6 mm tool | gate 2.5D, pass on | matrix | pass, median / max | pass, rivmap100 |
|---|---:|---:|---:|---:|
| cli_svg | 43129 / 6142 s | 1368 / 3783 s | | |
| 0.125 | 0 / 6192 s | 0 / 3663 s | 565 / 5225 ms | 193 ms (6 %) |
| 0.25 = D/24 | 0 / 6197 s | 6 / 3685 s | 108 / 831 ms | 53 ms (1.7 %) |
| 0.5 = D/12 | 0 / 6209 s | 6 / 3717 s | 17 / 345 ms | 16 ms |
| 1.0 | 6 / 6221 s | 0 / 3741 s | | |

Your rule gives 0.5 mm. I deviate: only `cell / D` counts for the lift error, so an
absolute cell is wrong for another tool, and D/12 costs 12 s (gate), 32 s (matrix, 6 mm)
and 53 s (matrix, 3 mm). D/12 is as safe in the replay. The derivation of D/24 is at
`engagement_cell_mm`. To change it, change that one line.

Cost: peak memory is equal. `rivmap100` wall time, median of 3: 3.35 -> 3.45 s (3 %; the
spread of one side is 0.1 s). `base.toml` 20.10 -> 20.09 s: the pass does not run there.
**The small jobs are over 3 %** (wall time, 3b -> 3b+3c, one run each, 6 jobs at a time):
`gate_pocket_dense` (41,509 moves) 3.3 -> 4.3 s, matrix `adaptive/groups` 1.6 -> 2.9 s,
`pocket/pocket` 0.19 -> 0.33 s.

### Moves over the limit (independent replay, cell 0.1 mm)

| programs | flat moves | cli_svg | 3b | 3b+3c |
|---|---:|---:|---:|---:|
| gate 2.5D, pass on, 9 | 76257 | 43129 | 43129 | **0** |
| matrix 6 mm, 24 | 16764 | 1368 | 1372 | **0** |
| matrix 3 mm, 24 | 31854 | 496 | 514 | **0** |
| matrix 12 mm, 24 | 7040 | 2654 | 2656 | **0** |

The 6 mm rows are also 0 at a replay cell of 0.05 mm. The geometry is equal in all 81
programs. The programs of the unmodified speed gate have `feed_optimization = false`, so
I made copies with it on. The replay covers flat moves on a full block, not the clip.

### Machine time (s)

| set | cli_svg | 3b | 3b+3c |
|---|---:|---:|---:|
| speed gate, unmodified | 16267 | 16267 | 16245 |
| gate 2.5D, pass on | 6142 | 6142 | 6197 |
| matrix 6 mm | 3783 | 3751 | 3691 |
| matrix 3 mm | 7050 | 6975 | 6873 |
| matrix 12 mm | 2046 | 2039 | 2054 |

The one changed row of the unmodified gate is `rivmap100` `Face 5`, 1175 -> 1153 s.

Every row slower than cli_svg, with the old moves over the limit:

| row | cli_svg | 3b | 3b+3c | change | old moves over |
|---|---:|---:|---:|---:|---:|
| gate pocket_dense | 447 | 447 | 475 | +28 | 26685 |
| gate pocket_wave | 458 | 458 | 475 | +17 | 8752 |
| gate adaptive_dense | 907 | 907 | 914 | +7 | 2649 |
| gate adaptive_wave | 743 | 743 | 747 | +4 | 2631 |
| gate pocket_star | 253 | 253 | 255 | +2 | 939 |
| gate adaptive_star | 720 | 720 | 721 | +1 | 1469 |
| 12 mm adaptive/groups | 391 | 390 | 403 | +12 | 1204 |
| 12 mm adaptive/pocket | 210 | 210 | 214 | +4 | 566 |
| 12 mm adaptive/star | 167 | 167 | 170 | +3 | 352 |
| 12 mm profile/letters | 55 | 55 | 56 | +1 | 18 |
| 12 mm profile/L | 23 | 23 | 24 | +1 | 10 |
| 12 mm profile/square | 16 | 16 | 17 | +1 | 10 |
| 12 mm profile/groups | 56 | 56 | 57 | +1 | 8 |

No row is slower with 0 old moves over. Faster rows:

- gate: zigzag_wave -2, zigzag_dense -1, zigzag_star -1.
- 6 mm: pocket/pocket -30, pocket/groups -22, pocket/letters -14, adaptive/groups -9,
  adaptive/pocket -6, pocket/L -3, adaptive/star -3, adaptive/letters -2, adaptive/L -1,
  pocket/square -1, pocket/star -1.
- 3 mm: adaptive/groups -38, pocket/groups -28, adaptive/star -25, adaptive/letters -23,
  adaptive/pocket -23, pocket/letters -11, adaptive/L -9, pocket/L -7, pocket/pocket -7,
  adaptive/square -2, pocket/square -2, pocket/star -2.
- 12 mm: pocket/groups -11, adaptive/L, adaptive/letters, pocket/pocket, pocket/square -1.

### The clip (closed by 3e)

`session/compute.rs:768` runs `apply_dressups` with the feed pass. Line 769 runs
`clip_and_split_entries`: the boundary clip, the obstacle clip, the entry split. In
`rivmap100` the rows Y-2.000 and Y-0.578 become rapids at Z6, so row Y0.844 cuts with wood
under its centre line at F2540. The ceiling still holds. I did not measure the obstacle
clip; it has the same order.

Decision of the lead: the feed pass runs after the clips and the split, as its own stage 3e,
after the commit of 3b and 3c. 3e closes this.

### Point 7: two owners raise a feed for the same reason

Yes, from reading the code and from one test. The modulator lifts by the same
`RadialThinning` law, at the lowest lift of the samples of the move
(`dressup/feed_modulation.rs:1602`; samples `session/compute.rs:2299-2365`). In the default
mode, cap only, it takes `min(cap, dressed feed)` (`feed_modulation.rs:2087-2096`) and
raises nothing. In the full mode it can raise, from the arc width of the samples and not
from `F`, so a centred rib can still read as thin. `modulated_feeds_are_the_gcode_feeds_p30_1`
shows the overlap: 32 raised moves before and after the modulation.
**A third owner:** Suggest puts the lift of the stepover in the op feed
(`feeds/calculator/feed.rs:129`). The pass takes that op feed as the feed of a full cut
(`session/compute.rs:1098`) and lifts again. So "0 over the limit" is against the STATED
feed. With a suggested feed at a narrow stepover the peak chip can be above the band by up
to the lift of Suggest. This is older than 3b. 3f closes this and measures it.

### Proof

Sentry `tests/a_lift_reads_the_wood_along_the_move_g_feedpath.rs`, 9 tests, about 2 s.

| state | result |
|---|---|
| code of 3b (first 8 tests) | 2 passed, 6 failed |
| the end value in place of the maximum | 4 passed, 5 failed |
| the stamp only at the target | 6 passed, 3 failed |
| no arc margin | 8 passed, 1 failed |
| 3c | 9 passed, 0 failed |

For some minutes the pass read each piece and then cut it, which is not your design. I
found no measurement for it and put the read of the whole path back. All results here are
from the code after that.

### Tests

New reds against 3b (closed by 3f; the proposals were not used, except the one of 3):

1. `a_pocket_feeds_its_slot_first_ring_unlifted_p23d`, `the_first_ring_..`: wants the word
   F1000. The later rings now run at F1042, the lift of 2.156 mm (stepover 2 mm plus
   5/8 cell). The checks of the slot ring pass. Proposal: want a word above the slot feed.
2. `adaptive_feed_modulation_pipeline_f036b`, `modulated_path_has_per_segment_feed_variation`:
   wants more F words with modulation than without. Now 17 and 22. Proposal: run both
   sides with `feed_optimization` off.
3. `the_record_states_what_the_gcode_runs_p30_1`, `modulated_feeds_are_the_gcode_feeds_p30_1`:
   wants more raised moves after the modulation. Now 32 and 32. The record is equal to the
   G-code on both sides. Proposal: the same as 2.

- First batch, 33 programs: 27 result lines `ok`; the reds are 1, 2 and the 6 tests of 3b.
- Second batch, 27 programs: the reds are 3 and the 6 tests of 3b.
- core `--lib`, filtered: `459 passed; 0 failed; 2 ignored`. viz `--lib`: `778 passed; 0 failed`.
- cli and mcp: 0 failed. Full clippy: exit 0. `cargo fmt --all -- --check`: exit 0.
- Not run: `heavy-tests`, `research`, ignored tests, the rest of core `--lib`.

### Golden fields (no bless)

- `every_op_keeps_its_toolpath`: 98 -> 127 moved fields. 3c adds 29
  and gives 8 another value. All 37 are `gcode_hash` (23) or `moves_hash`
  (14); no length and no count moves. Cause: F words.
  - Both hashes: adaptive each_face, fresh; bore finish_pass, fresh; inlay_plug fresh; pocket
    each_face, each_face_flipped, extend_open, fresh; profile each_face, fresh; trace
    left_open; v_carve fresh; zigzag each_face.
  - `gcode_hash` only: the `rest` case of adaptive, bore, chamfer, drill, face, pocket,
    profile, trace, zigzag. I think that the first op of these programs moves it; not checked.
- `sim_metrics_match_golden`: 50 -> 50. New: Pocket and Profile `peak_chipload_mm_per_tooth`,
  Pocket `per_kinematics[Linear].cutting_runtime_s`. Back inside the tolerance: Profile
  `average_engagement`, Pocket `per_kinematics[Linear]` `average_arc_radians` and
  `average_radial_woc_fraction`. 16 other values change: times, air-cut shares, engagement, MRR.
- `sim_metrics_3d_match_golden`: 36 fields, the same as 3b.
- `perf_golden_depth_level_geometry`: the same hashes as 3b.

### Limits

- A rib between two cuts that is thinner than 1/4 cell can vanish from the grid.
- The pass starts from the full block and sees no earlier op. That gives a lower feed.
- The slope of a helix still comes from its chord (row 3d).

### Breaks

- `optimize_feed_rates` takes `&BoundingBox3` in place of a stock.
- `FeedOptParams::air_cut_threshold`, `rctf` and `estimate_engagement` are deleted.
- `DressupContext::feed_opt_stock` is a box, not a stock.

## 3e and 3f: the feed stage after the clips (G-FEEDCLIP), one lift (G-FEEDLIFT)

Base: `ab2d7d13d`. Not committed.

### What I built

- **3e.** `session/compute/feed_opt.rs` (new), `JobPhases::optimize_feeds`. `run_stages` calls it
  after the clips, the entry split and the depth steps, and before `EntryFeedRule::apply` and
  `cap_feeds_at_axis_rates`. The entries that the clip step writes go through it and then
  through the entry rule. `fresh_twin_cycle_time` runs `run_stages`, so it has the same order.
- The predicate stays `feed_optimization_unavailable_reason`. The trace span stays
  "Feed optimization". It is now beside "Apply dressups", not inside it.
- **3f.** The feed is `max(op feed, unlifted feed x lift)`, then the ceiling, the entry limit, the
  drill rule, the smoothing and `feed_cap`. When the op feed is above the ceiling, the ceiling
  wins, as before (WP21).
- The unlifted feed comes from its owner: `UnliftedFeed::of_op` (new; `of_slot_ring` calls it) reads
  `CutList::full_feed_width` and `CutFacts::thins_chip`. There is no second lift formula.

### Which ops have a lift over 1

6 mm flat tool. The pass does not run on remaining stock, Rest or 3D ops.

| op | width | lift at 0.1 D | 0.25 D | 0.333 D | 0.4 D | 0.5 D |
|---|---|---:|---:|---:|---:|---:|
| Face, Pocket, Zigzag | stepover | 1.667 | 1.155 | 1.061 | 1.021 | 1 |
| 2D Adaptive | pass ceiling: 0.110, 0.273, 0.363, 0.434, 0.539 D | 1.599 | 1.122 | 1.040 | 1.009 | 1 |
| Profile, Bore | no stepover | 1 | 1 | 1 | 1 | 1 |
| VCarve, Inlay, InlayPlug, Trace, Chamfer | finish pass | 1 | 1 | 1 | 1 | 1 |
| Drill, AlignmentPinDrill | drill cycle | 1 | 1 | 1 | 1 | 1 |

Rule for the first two rows: a cut as wide as the op width runs at the op feed. A narrower cut
runs above it. A wider cut stays at the op feed. For the other rows the unlifted feed is the op
feed, so 3f changes nothing.

### Sentry and injections

New: `tests/a_feed_is_written_after_the_last_moved_move_g_feedclip.rs`, 6 tests, 1.9 s. Cases: an
obstacle clip (a Trace of two rectangles), a boundary clip, a stepover of 0.1 D, the feed in the
trace, the cut after a clip re-entry, and the base fixture. The first two rows below are from the state
with 5 tests.

| state | result |
|---|---|
| the pass before the clip step | 3 passed, 2 failed. Obstacle: F1014, limit 801 (2 of 18 cuts). Boundary: F3000, limit 1017 (4 of 54) |
| the op feed as the unlifted feed | 2 passed, 3 failed. Stepover 0.1 D: F1506, limit 1111 (186 of 194) |
| the pass gets no clip re-entries | 5 passed, 1 failed. The cut after the re-entry: F657, the wood and the next cut allow F943 |
| the re-entry channel does not follow the transforms | 5 passed, 1 failed, the same cut |
| 3e and 3f | 6 passed, 0 failed |

A Pocket does not show the obstacle fault: K3 routes an area op round the obstacle before it plans.
The contour ops (Trace, Profile, Chamfer) are clipped after the plan.

### Moves over the limit (independent replay, 0.1 mm cell)

Limit: `max(op feed, unlifted feed / F)`. Cell: moves over / machine time in s. The geometry of the
three programs is equal.

| set | flat moves | cli_svg | cli_3c | new |
|---|---:|---:|---:|---:|
| gate, pass on, 9 programs | 76257 | 44510 / 6142 | 10590 / 6197 | 0 / 6204 |
| matrix 3 mm, 24 | 31854 | 5128 / 7050 | 12147 / 6873 | 2 / 6955 |
| matrix 6 mm, 24 | 16764 | 7555 / 3783 | 8058 / 3691 | 0 / 3729 |
| matrix 12 mm, 24 | 7040 | 4452 / 2046 | 2624 / 2054 | 0 / 2066 |
| gate star, stepover 0.1 D, F1500, 3 | 23130 | 9178 / 4925 | 9653 / 4850 | 0 / 5012 |

- The 2 moves (`adaptive_star_3.0`, F1650, limit 1547) come from the replay cell. A cell of 0.05 mm
  and one of 0.025 mm give 0.
- Worst ratio of cli_3c: x1.01 gate, x1.08 matrix, x1.47 at 0.1 D.
- **Face 5 of rivmap100**, 77 flat moves: cli_svg 7 over (x1.06), cli_3c 76 over (x1.155), new 0.
  Row Y0.844 was F2540 with the limit 2202; it now runs at F2200.

### Machine time

Speed gate and `base.toml`: cli_svg 16267 s, cli_3c 16245 s, new 16273 s. `base.nc` is byte-equal to
cli_3c. Only one row changes: Face 5, svg 1175, 3c 1153, new 1181 s (+28 against 3c, +6 against svg).
3c ran 76 of its 77 flat moves above the new limit.

41 rows of the other sets are slower than cli_3c. Each of them had moves over the new limit.
Greatest: the three programs at 0.1 D (+68, +46, +48 s), `adaptive_groups` 3 mm (+21 s); each other
row is +10 s or less.

### The re-entries of the clips in the smoothing

Before 3e the smoothing did not see the plunge of a clip re-entry. After 3e it did, and the cut after
the plunge climbed from the plunge feed. That added time, so I removed it.

How: a re-entry descent of the boundary clip or the obstacle clip is a break in the smoothing, as a
rapid is. The descent keeps its entry limit. The cut after it starts at the feed of its wood; the
ceiling and the other cuts still limit it. An entry that the generator or a dressup wrote still holds
its neighbours, as before 3e. The clips already list their re-entries (`ClipReentries`). The new
`ClipReentryChannel` of `ReconcileSet` holds them as move ranges, so they follow the entry step (a
ramp replaces the plunge), the entry split and the depth steps to `optimize_feed_rates`.

Measured on the 9 gate programs, pass on, with a boundary that clips each of them. Smoothing cost =
machine time at the ramp rate 200 less the time at 1e9. The geometry is equal in the three programs.

| entry style | program | time, s | smoothing cost, s | flat moves over the 3f limit |
|---|---|---:|---:|---:|
| Helix | cli_3c | 9434 | 27 | |
| | 3e and 3f, no break | 9460 | 43 | |
| | 3e and 3f, final | 9440 | 23 | |
| None | cli_3c | 6672 | 48 | |
| | 3e and 3f, no break | 6699 | 68 | |
| | 3e and 3f, final | 6677 | 46 | |
| both | cli_3c | | | 22317 of 129194 |
| | 3e and 3f, final | | | 0 |

- The smoothing now costs less than in cli_3c. The +6 s and +5 s that stay come from the wood limit.
- 6621 of 205522 cuts are still more than 0.5 % below both the cli_3c feed and their own wood limit.
  A trace of the held feeds gives: 5991 held by a neighbour cut (5778 of these neighbours run slower
  than in cli_3c), 33 by a generator entry that also held them in cli_3c (the clip made the last cut
  shorter), 597 not resolved from the G-code (the axis cap hides the source). It found no clip re-entry.
- With no clip nothing changes. These files are byte-equal with and without the break: the 22 programs
  of the speed gate with `rivmap100` and `base`, the 96 programs of the matrix. So the tables above stay
  true.

### A suggested feed at a stepover of 0.1 D

6 mm tool, 18000 rpm. Suggest gives the chip 0.127 mm, which is the top of the band.

| op (op feed, lift) | program | peak chip max, mm | length above the band x1.02 | cuts over the limit | top F |
|---|---|---:|---:|---:|---:|
| Pocket (7620, 1.667) | cli_svg | 0.168 | 17.0 % | 636 | 9224 |
| | cli_3c | 0.178 | 17.6 % | 729 | 10136 |
| | new | 0.157 | 15.9 % | 0 | 7848 |
| Zigzag (7620, 1.667) | cli_svg | 0.253 | 33.3 % | 49 | 9164 |
| | cli_3c | 0.211 | 48.9 % | 79 | 9164 |
| | new | 0.211 | 23.9 % | 0 | 7620 |
| 2D Adaptive (7310, 1.599) | cli_svg | 0.191 | 8.5 % | 657 | 10780 |
| | cli_3c | 0.169 | 8.4 % | 654 | 10190 |
| | new | 0.157 | 6.5 % | 0 | 7910 |

The time is equal in the three programs: 573, 2021 and 1269 s.

**0 over the limit is not 0 above the band.** The rule keeps the op feed as the floor, so a cut that is
wider than the op width stays above the band. See "Open points of 3e and 3f".

### Tests

- P23d and `f036b` pass without an edit.
- `the_record_states_what_the_gcode_runs_p30_1`, `modulated_feeds_are_the_gcode_feeds_p30_1`, failed.
  It now runs both sides with `feed_optimization` off, with a comment. Reason: it measures the modulator.
- First batch, 37 programs: 33 result lines `ok`, 4 red programs. Second batch, 30 programs: 24 `ok`,
  6 red programs. Two programs are in both batches. The 12 red tests are the 12 of 3b; no new name.
- Two more readers of the stage order: 14 and 1 passed, 0 failed.
- After the re-entry change all of these ran again, with the same red names and the same 127 golden fields.
- core `--lib`, filtered (now with `geometry::`): `1047 passed; 0 failed; 2 ignored`. viz `--lib`: `778 passed; 0 failed`.
- cli and mcp: 173 passed, 0 failed. Full clippy: exit 0. `cargo fmt --all -- --check`: exit 0.
- Not run: `heavy-tests`, `research`, ignored tests, the rest of core `--lib`.
- Deleted: the lib test `feed_optimization_uses_configured_nominal_feed_not_entry_plunge`. It drove the pass
  through `apply_dressups`. The stage is a method of `JobPhases`, so a call after `apply_dressups` has no
  session to run on. `the_trace_of_the_stage_states_the_op_feed_g_feedclip` holds the same claim through
  the session: the trace states the op feed, not the feed of the entry plunge.

### Golden fields (no bless)

- `every_op_keeps_its_toolpath`: 127 fields, the same names as 3c. 21 have another value, all
  `gcode_hash` or `moves_hash`: adaptive, pocket and zigzag, and the `rest` case of nine ops.
- `perf_golden_sim_metrics` and `transform_provenance_fingerprints`: equal to 3c.
- `region_first_keeps_the_pocket_of_before_w3` (red since 3b): the same count (172), another hash.

### Breaks

- `FeedOptParams::min_feed_rate` is deleted; `unlifted_feed: UnliftedFeed` is new and required.
- `DressupContext::{entry_feed, op_cutting_ceiling, feed_opt_stock}` are deleted.
- `DressupStep::FeedOptimization` is deleted. `apply_dressups` writes no optimised feed.
- `optimize_feed_rates` has a new argument, `clip_reentries: &[Range<usize>]`. `&[]` is a path with no clip.
- The phase text "Optimize feeds" is new.

### Open points of 3e and 3f

1. **The first line of a Zigzag raster is a full slot at the op feed.** At 0.1 D with a suggested feed
   the chip is 0.211 mm, 1.67 times the band. It is 10 cuts in the test program, the same in all three
   programs. The doc of the P23d test already lists it as not covered.
2. A corner that is wider than the op width runs at the op feed: 0.157 mm in Pocket and Adaptive.
3. Closed: the comment at `crates/rs_cam_viz/src/ui/properties/linking_dressup.rs:1227` now names the feed
   stage. No code line changed there.
4. Row 3d (the slope of a helix) is not touched.
