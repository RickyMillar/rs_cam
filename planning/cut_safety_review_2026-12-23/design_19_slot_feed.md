# Design of row 19: one owner for the place of a slot (G-SLOTPLACE)

Marks: [C] read in the code at `3fc9d3436`, [M] measured, [I] inferred. Core paths start at
`crates/rs_cam_core/src/`. "Slot" here means: the wood in front of the tool reaches the centre line of the tool
(width >= R).

## 1. Recommendation
1. Add one generation stage that reads the wood in front of each fed move. It splits the move at each slot and
   caps the slot at the unlifted feed.
2. Put it in the place of `cap_slot_rows`, before `optimize_feeds`. It runs for every op, for each stock source,
   with `feed_optimization` on or off.
3. The repair pays. The largest case is not 2D Adaptive. The DEFAULT 3D Rough strategy (`ContourParallel`) has
   no slot cap: 2329 mm of true slot at the op feed in `adaptive3d.nc` (+11.26 s of 381.5 s), 238 mm in the
   rivmap100 rough (+1.51 s of 54.4 s) [M].
4. The stage then replaces the Pocket rings and the raster rows. Those programs do NOT stay byte-equal: -0.12 s
   to +0.29 s for each program [M].
5. It closes 3h, and the place part of 3i. The declarations in `cuts.rs` are a separate last stage, because they
   change proposals. That needs a ruling.

## 2. The design

### The rule
A piece of a fed move is a slot when `front_width_mm >= R`. Its feed becomes `min(present feed,
FeedByWidth::at_width(engaged_diameter_mm()))`, and its `feed_cap` becomes the same value (`min` with a cap that
exists).

- `R` is not a typed constant. It is the width where the lift law itself becomes 1 (`RadialThinning::lift`,
  `feeds/geometry.rs`) [C].
- The stage only lowers feeds. The lower geodesic caps stay.
- The other parts of a split move take the feed of the move as their `feed_cap`, as `dressup/slot_rows.rs` does
  today [C].

### Types and places
| Item | Place | Owns |
|---|---|---|
| `WoodAhead` (new) | `dressup/wood_ahead.rs` | the walk: the stock under the moves, the cut table, the read and the stamp. Move `path_points`, `above`, `GridSpan`, `stock_under` and `engagement_cell_mm` here from `feedopt.rs` |
| `StartStock<'a>` (new) | the same file | `Block(&BoundingBox3)` or `Machined { block, prior: &TriDexelStock }` |
| `cap_slots(annotated, params) -> Option<Transformed<Unreconciled>>` (new) | `dressup/slot_feed.rs` | the PLACE of a slot, and the split |
| `JobPhases::cap_slots` (new) | `session/compute/slot_feed.rs` | the parameters of one op |
| `FeedByWidth` (exists) | `feeds/geometry.rs` | the NUMBER. No change |

`WoodAhead` has two methods:
- `read_then_cut(from, mv) -> Option<f64>`: reads the whole move, then stamps it. `feedopt` uses it, so the
  `feedopt` programs stay byte-equal.
- `read_pieces(from, mv, on_piece)`: for each piece of at most D, read it. If the width is below R, stamp the
  piece and go on. If not, read and stamp the piece again in steps of one cell. The coarse read never gives less
  wood than the fine read, so the skip is safe [I from the maximum rule in the doc of `front_width_mm`].

`StartStock::Machined`: use the same grid as `Block`, then lower each column to `conservative_top_at` of the
prior stock (`stock/dexel.rs`). An edge that comes from the prior stock then has at most one prior cell of wood
too much.

### What the stage does with each move
1. Return before any grid when `at_width(R) >= op feed`. This covers the finish families, Profile, Trace and
   Bore, where the lift is 1 [C]. Do not match on the op type.
2. Stamp EVERY fed move, also a move that the stage does not change.
3. Do not change a rapid, `MoveIntent::Drilling`, or a move that `EntryFeedRule::limit` already holds at or
   below the slot feed.
4. Join slot pieces over move ends: a run is a length of path, not a move. Contours have many moves that are
   shorter than one cell.
5. Grow a run to the shortest part, and join two runs that are nearer than that. Take the rule from
   `session/compute/slot_rows.rs`: the larger of `SHORTEST_PART_PRINT_STEPS` print steps and `(fast^2 - slow^2)
   / (2 accel)`. Use the direction of the path at the run for `effective_accel`.
6. Split a line at a point on the line, with Z interpolated. Split an arc at a point on the arc, and give each
   part its own `i`, `j` to the same centre.
7. Write `old_to_new` ranges and use `Transformed::from_remap`, as today.

## 3. The stages and the edit list
One stage for one agent. Start after the agent in `dressup/` has finished. There is no switch: S3 deletes the
old owners.

**S0. The instrument.** Move the `Wood` replay of `tests/a_raster_feeds_its_slot_line_unlifted_g_zigzagslot.rs`
to `tests/common/`. Write the new sentry (section 4) with the cases that are red today. Gate: the raster sentry
is green, and the new cases are red.

**S1. Extract the walk.** Create `dressup/wood_ahead.rs`; `feedopt.rs` uses `read_then_cut`. Gate: the 22
programs of the speed gate are byte-equal; `a_lift_reads_the_wood_along_the_move_g_feedpath` and
`the_board_is_wood_for_the_feed_g_boardfeed` are green.

**S2. Add the stage.** `dressup/slot_feed.rs`, `session/compute/slot_feed.rs`, one call in `run_stages` directly
after `cap_slot_rows`. `StartStock` comes from `gen_initial_stock`: `None` gives `Block`. Correct the text of
`UnliftedFeed::of_slot_ring` ("Not covered"). Gate: the new sentry is green; the seconds agree with section 6;
`every_op_keeps_its_toolpath` changes only for ops in the table; the generation time is measured (section 5).

**S3. Delete the old owners.** Needs ruling 2. Delete:
- `SlotFirstRings` and its parameter in `ops/pocket.rs`;
- `slot_ring_feed` and `first_rings` in `compute/execute/clearing_2d.rs`;
- `dressup/slot_rows.rs`, `session/compute/slot_rows.rs`, the call;
- `raster_rows`, `RasterRows` and `count_rows`, if `rg` finds no other reader.

Keep `UnliftedFeed::of_slot_ring`: Suggest prints it. Then change these tests:
`a_pocket_feeds_its_slot_first_ring_unlifted_p23d` (the rule is now the width, not the ring index), claim 4 of
the raster sentry (`count_rows` goes away), and `thin_organic_island_widths`. Update `dressup/CLAUDE.md`. Gate:
each program is in -0.12 s to +0.29 s of today, plus the S2 change.

**S4. The declarations.** Needs ruling 4. In `compute/catalog/cuts.rs`, `DeclaredFeed::of_kind` gives `Unlifted`
for `CutKind::FirstPass(_)`. Suggest prints the slot feed for each op with a lift. Then `SlotRing` and
`FirstPass` have the same feed: join them if no reader needs both. Files that read `CutKind::SlotRing`:
`limits/{sample,cut}.rs`, `dressup/feed_modulation.rs`, `session/emitted_feeds.rs`, `tool_load/groups.rs`,
`feeds/{planned,engagement}.rs`; in viz `app/mcp/generation.rs` and `mcp_server.rs`. Gate: the list of changed
proposals goes to the lead before the merge.

## 4. The sentry
`tests/a_slot_runs_at_the_unlifted_feed_in_every_op_g_slotplace.rs`. It replays the emitted G-code on its own
height map, not on `WoodAhead`. Claim (a) is the claim of the raster sentry: no run of slot steps, longer than the
round end of a row plus one step, is above the slot feed.

Cases: 2D Adaptive with `slot_clearing`; 3D Rough `ContourParallel`; contour Pocket with an island; Zigzag from
remaining stock; Zigzag and Face after a reorder; a job with fitted arcs. Run each with `feed_optimization` on
and off.

More claims:
- (b) No part is above the feed of its source move.
- (c) A place whose true width is below `R - sqrt(2) cell`, less the round end and the shortest part, keeps its
  feed. This holds the operator condition.
- (d) A finish op and a Profile get no `feed_cap` from the stage; the golden test holds their programs.
- (e) The path is equal: each split point lies on its source line or arc.
- (f) Non-vacuity: each case has slot length above 0 in the replay.

Injections that must go red:
1. Remove the stage: claim (a) in each case.
2. Do not write `feed_cap`: claim (a) with `feed_optimization` on.
3. Start from the full block for remaining stock: claim (c).
4. Do not stamp the moves that the stage does not change: claim (c).
5. Put the stage before `apply_dressups`: claim (a) after a reorder.
6. Set the feed of the whole move in place of a split: claim (c).
7. Put the threshold at the stepover in place of R: claim (c), 2D Adaptive.
8. Skip arcs: claim (a) in the arc case.

## 5. Stop rules
Stop and report to the lead when:
- a program of S1 is not byte-equal;
- a program gets more over the value of section 6 than the growth of its runs to the shortest part explains
  (about 0.4 s in the Zigzag at 0.1 D, section 6);
- a finish op or a Profile changes;
- the stage takes more than 3 % of the job time on rivmap100. That is the limit that `engagement_cell_mm` states
  for the same walk [C];
- an existing sentry must become weaker, other than the three of S3;
- S4 makes a proposal deeper and the lead has not ruled.

## Evidence (for the lead)

### 6. Cost in seconds (question 4)
Method [M]: `design19/rep3.c` replays the emitted program. The truth is a height map of 0.1 mm (0.3 mm for the
18 mm tool), in steps of 0.2 mm. The rule reads a grid of D/24 as the front query does. "Wrong" is the length
that the rule slows where the true width is not over the lift width. The model has no acceleration. Rows marked
R have the old caps reset first, so they show the state after S3.

| Program | Level cut | Change | Slowed | Wrong |
|---|---|---|---|---|
| `adaptive3d` (default strategy, stepover 1.5) | 381.5 s | **+11.26 s** | 2425.6 mm | 49.0 mm |
| `rivmap100`, 3D Rough (stepover 1.2) | 54.4 s | **+1.51 s** | 247.3 mm | 5.0 mm |
| `rivmap100`, Face 5 (R) | 230.7 s | 0.00 | - | 2.6 mm |
| `base` (wanaka back), 18 mm geodesic rough | 1359.9 s | +0.31 s | 365.6 mm | 3.6 mm |
| `pocket_star` / `wave` / `dense` (R) | 109 / 233 / 233 s | +0.17 / +0.03 / +0.03 | - | 9.0 / 0.1 / 1.8 mm |
| `zigzag_star` / `wave` / `dense` (R) | 104 / 225 / 225 s | -0.12 / -0.11 / -0.11 | - | 0.4 / 8.7 / 7.9 mm |
| `adaptive_star` / `wave` / `dense` | 201 / 321 / 343 s | +0.12 / +0.17 / +0.19 | - | 41.5 / 16.3 / 29.8 mm |
| 3 Profiles, 7 finish programs | - | 0 by rule 1 [C] | 0 | 0 |

The `base` row uses a lift width of 6.0 mm, which I estimated from the pass ceiling at stepover 5.5 [I]. I did
not replay the other ops of `base` and `rivmap100`; their lift is 1, or about 1.006 for the Face of `base`.
The test jobs at 0.1 D (6 mm, stepover 0.6, F2000):

| Job | Level cut | Change | Remark |
|---|---|---|---|
| 2D Adaptive, `slot_clearing` on | 126.1 s | **+3.63 s** | 208 mm slowed, 0.6 mm wrong |
| 2D Adaptive, off | 156.0 s | +0.01 s | |
| Pocket / Zigzag (R) | 146 / 143 s | -0.05 / +0.29 s | |
| Pocket with an island of 20 x 20 (3h) | 115.4 s | **+2.84 s** | 138.8 mm of slot over the feed, 3.1 mm wrong |
| Zigzag from remaining stock (3i) | 142.1 s | **+1.57 s** | 78.6 mm, 0 mm wrong |

So the time goes to true slots. The model does not include the growth of a run to the shortest part. Its limit
in the Zigzag at 0.1 D is about 0.4 s: 74 runs, 0.3 mm each, 0.02 s for each mm [I].

**Generation time.** The feed optimisation has the same walk. `pocket_dense` (233 s of cut) takes 6.08 s of CPU
without it and 7.00 s with it: +0.9 s (the minimum of 3 runs each, on a loaded machine) [M]. `adaptive_dense`
and `zigzag_dense` had noise of 1 s to 4 s, so I give no number for them. The doc of `engagement_cell_mm` gives
1.7 % of the job time on rivmap100 [C]. With `feed_optimization` on, a job has two walks. The fine read in a
slot adds time that I did not measure; S2 must measure it.

### 7. Question 1: the options
**(a) `feedopt` below the op feed: no.** The operator can turn it off. It refuses remaining stock and all 3D
ops, so it misses the largest case [C]. One move has one feed there: without a split, the 143 s Zigzag gets +93
s, and the 2D Adaptive +30 s [M]. Its smoothing also slows the cuts beside a slot [C].

**(b) A separate stage: yes.** It sees the final order, the arcs and the stock. It reads no op type.

**(c) Each planner declares its slots: no.** It is exact for the slot lines of 2D Adaptive. But a planner does
not know the later reorder. The first ring of `ContourParallel` is a slot only for some stepovers, stocks and
earlier levels [C, `clear_z_level_contour_parallel`]. The place would keep many owners.

The cause of the fact of the lead: `segments_to_toolpath` of 2D Adaptive writes no `feed_cap`, and no owner of
the place covers this op [C].
The op feed keeps its meaning on the charts. A slot part shows a lower feed, as the Pocket ring does today.

### 8. How I tried to disprove the stage
1. **"The grid sees slots that do not exist."** Wrong length: 0 to 49 mm for each program, in the tables. With
   the threshold at 0.6 R it is 881 mm in `pocket_star` and 925 mm in `pocket_wave` [M]. So R is the correct
   place.
2. **"Lower each width over the lift width, not only slots."** This is stricter, but 2D Adaptive (off) gets
   +12.46 s and 1483 parts, and `pocket_dense` gets 2589 parts for a feed change of 2 % [M]. Rejected.
3. **Weakness that stays:** a width just below R keeps almost the full excess. What stays above 1.1 times the
   chip: 73 mm at row ends in the Zigzag, each run at most 1 mm; 69 mm in the rivmap100 rough; 22 mm in
   `adaptive3d` [M]; and the item below.
4. **A different defect, not a slot.** 2D Adaptive with `slot_clearing` off, at 0.1 D, cuts 1531 of 5016 mm
   above its lift width, usually 1.15 to 1.4 times the chip. The planner cell of 0.5 mm permits it. A feed
   repair costs +7.56 s of 156 s [M]. At 0.4 D the excess is at most 1.009. New row.
5. **"The geodesic rough gets slow."** +0.31 s of 1360 s [M].

### 9. Question 2: why Pocket and Zigzag are not byte-equal
- The split points come from a grid, not from the exact row geometry.
- Rows with a width between the stepover and R get no lower feed any more. This gives the -0.12 s.
- `pocket_star` has true slots at thin places that no ring index finds. This gives the +0.17 s.

### 10. Question 3: rows 3h and 3i
3h closes in S2. 3i: the place closes in S2. The declaration then no longer needs the stock source, because the
stage holds the slot feed for each source. Until S4 the row "first slot, chip max" stays too strict, not unsafe.
The report `fix_4b_3g_feeds_report.md` (list C) shows what S4 does: it removes red rows, proposes deeper passes
(D6 2.38/3.09 to 3.41 mm) and adds advisories.

### 11. Question 5: is the lifted feed over a printed limit?
The row that Suggest serves for 6 mm hardwood is `amana-flat-hardwood-adaptive-6000-2f-spektra`: 0.127 mm per
tooth (`data/vendor_lut/observations/amana_flat_end.json`; Spektra chart v24, page 1, 2 flute, 6 mm, 0.0050 in).
It is one printed value, not a range [C].

| Slot at the op feed | Feed, rpm | Chip | Against 0.127 |
|---|---|---|---|
| test job of the lead | 2000, 18000 | 0.056 mm | 44 % |
| Suggest, Pocket 0.6 mm, without its slot cap | 3999, 9448 | 0.212 mm | **1.67** |
| Suggest, 2D Adaptive 0.6 mm | 3999, 9849 | 0.203 mm | **1.60** |
| Suggest, 3D Rough 1.2 mm (rivmap100) | 5714, 18000 | 0.159 mm | **1.25** |
| rivmap100 as saved | 2400, 18000 | 0.067 mm | 52 % |
| Suggest, 2D Adaptive 1.5 mm | 3999, 14031 | 0.143 mm | **1.12** |
| Suggest, 2D Adaptive 2.4 mm | 3999, 15609 | 0.128 mm | 1.01 |

So a slot is over the limit only when the op runs near the value of Suggest. It is large only at small
stepovers. At 0.4 D it is 1 to 2 %. In the test job the slot is under the limit, so `cap-only` correctly had
nothing to lower. Another printed row, Onsrud 52-200 at 1/4 in, gives 0.127 to 0.1778 mm
(`onsrud_spiral_52.json`): 0.203 is over it and 0.143 is inside it.

### 12. Questions for the lead
1. Is the slot of the default 3D Rough in row 19? I recommend yes: it is the largest case, and an exception
   needs a test of the op type.
2. May S3 change the Pocket and Zigzag programs by -0.12 s to +0.29 s? If not, stop after S2; three owners of
   the place then stay.
3. Do you want a new row for item 4 of section 8?
4. May S4 change the declarations, with the deeper proposals of list C?
5. The geodesic caps use the removal law and are lower than the chip law. I keep both, with `min`. Do you agree?

## Lead rulings, 2026-12-26

**No stage of this design is built this week. Row 19 is parked.** The lead ran the case that is over the printed limit
(2D Adaptive, `slot_clearing` on, F3999 at 9849 rpm, chip 0.203 mm, `chkslot/t5.py`):

- With no modulation: 192 mm of full width at 3999, and the warning `chipload.high`.
- With `cap-only`, the default: the same 192 mm at 2502 mm/min. That is 0.127 mm per tooth, the printed limit.

So one owner for all ops exists already, and it reads the simulated wood. It lowers a slot only where the limit asks.
S2 lowers each slot, also at 44 % or 52 % of the limit (`adaptive3d` +11.26 s, rivmap100 +1.51 s). That is time for no
useful cut, and the operator refused such time on 2026-12-23.

1. The slot of 3D Rough: covered by `cap-only` in the same way. No stage.
2. S3 and S4: not now. When row 3j or this row opens again, the number changes first: a slot takes the higher of the
   unlifted feed and the feed at the printed chip limit, and never more than the op feed. P23d is an operator ruling, so
   the operator decides that.
3. The 1531 mm above the lift width in 2D Adaptive at 0.1 D: covered by `cap-only` where the chip is over the limit. No row.
4. The geodesic caps stay, with `min`.
5. New row 20 (time) and row 21 (a program with no simulation).

