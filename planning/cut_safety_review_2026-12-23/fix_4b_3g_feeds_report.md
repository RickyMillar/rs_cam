# Report: repairs 4b and 3g, two feeds that were too fast (G-BOARDFEED, G-ZIGZAGSLOT)

Brief: `brief_4b_3g_feeds.md`. 4b is in commit `fa49a71ef`. 3g is in the tree and has no commit.
No move changes its place in either part. No golden file changed.

I had no advisor tool, so I made no advisor call. The lead reviewed the drafts before the first edit.

## Part 1: 4b, the board beside the block

### What I built

- `dressup/feedopt.rs`, `stock_under`: when a fed move goes below `block.min.z`, the grid covers the whole swept box.
  A column beside the block is full to the block bottom. The pass cuts it as it cuts the block.
- `dexel_stock/mod.rs`, `with_board_beside`: sets the columns of the board.
- With no fed move below the bottom, the grid is the grid of before.

### Difference from the brief

The brief asks for a grid that goes down past the deepest move. The grid does not need more columns in Z: the stock
has the existing "wood below the block bottom" state (`with_block_bottom`), and the board columns use it.

### Proof

| Check | Result |
|---|---|
| Sentry `the_board_is_wood_for_the_feed_g_boardfeed` | base 0 of 3; with 4b 3 of 3; red on 4 injections |
| Speed gate, 22 programs | 22 byte-equal |
| Board programs, 176 | 159 equal, 4 differ by feed only, 0 moved, 13 do not load in any build (old job files with missing fields) |
| Rim check below Z-24 | 0 cuts over the feed (base: 63 of 132 on `a_fd_3_8`) |

| Program | Cut seconds before | After |
|---|---|---|
| `a_fd_14_3_True` | 76.22 | 77.69 |
| `a_fd_14_8_True` | 100.54 | 102.01 |
| `a_fd_3_3_True` | 170.66 | 172.12 |
| `a_fd_3_8_True` | 212.93 | 217.33 |

All of the added time is in uncut board: about 1.5 s for each level in the board.

### Grid size and time

| Job | Grid cells before | After | Whole CLI run before (ms, median) | After |
|---|---|---|---|---|
| t_6, t_9 | 0.032 M | 0.042 M | 296; 331 | 300; 362 |
| t_big | 2.535 M | 3.066 M | 1599 | 1624 |
| t_worst | 0.037 M | 6.007 M | 312 | 540 |

I did not measure the time of the stage alone. The table gives the time of the whole CLI run.

The cell cap stays. On rectangles of 100, 600, 1500 and 3000 mm the feeds over the block are equal to the base.
A large rectangle Profile that leaves the block keeps F1000 on its board cuts, so its time increases:
915.6 to 1133.1 s at 600 mm, and 4084 to 5165 s at 3000 mm.

## Part 2: 3g, the slot parts of a raster

### What I built

- `dressup/slot_rows.rs` (new): `cap_slot_rows` reads the rows in their final order. It finds each part of a row
  where the cut is wider than the stepover, splits the row there, and gives the part the feed of its true width.
  It writes this feed as the feed and as `Move::feed_cap`.
- `session/compute/slot_rows.rs` (new) and `session/compute.rs`: the stage. It runs after the dressups and before
  the feed optimisation. It does nothing on remaining stock.
- `feeds/geometry.rs`, `FeedByWidth`: the one owner of the feed of a width. `UnliftedFeed::of_op` calls it.
- `compute/catalog/cuts.rs`, `OperationConfig::raster_rows()`: the op states its rows (stepover and angle).
- `gcode`: `PostFormat::coarsest_xyz_step_mm()` gives the print step of the writer. The shortest part uses it.
- `ops/zigzag.rs`: `LATTICE_EPS` is `pub(crate)`, so the tolerance has one place.

### The rule

- The width at a place is the smallest of three values: the distance to an earlier row at the same Z or deeper, the
  bound of the block, and the engaged diameter. A width above the stepover is a slot part.
- Each part starts `r - sqrt(r^2 - stepover^2)` sooner, because the end of the row beside it is round.
- The shortest part is the length for the change of speed, and at least 2 print steps.

### The invariant (Q1)

**The stage only lowers feeds: no part of a split row runs faster than the whole row did.** The rest parts of a split row
have the feed of the row as their cap. The post-simulation modulation keeps this cap too.

Two limits of this statement:

- The code holds the feed that the row had when it came to the stage, which is the op feed.
- The reason that the cap costs nothing (the feed optimisation reads the foremost wood of the whole move) is true when
  the slot part holds wood. Where an entry ramp cut the slot part before, the base could lift the whole row. I found no
  such row: in the 42 programs, 0 of 1468 split rows have a piece that is faster than its row in the base.

### Differences from the design

1. The stage gives the feed, not the generator. A reorder of the rows after the generation changes which row is a slot.
2. The op does not declare the slot in `OperationConfig::cuts` (Q3, lead ruling). Suggest does not print the feed.
3. Slot lines are split, with the approval of the lead. A cap on the full line costs more time.

### Users of the raster

| User | First row | Change |
|---|---|---|
| Zigzag, zigzag Pocket | full slot | slot parts have the lower feed |
| Face | starts beside the block; the width depends on the stock offset | judged by the width in the block |
| V-carve, Inlay clearing | the op is Trace or Finish, with a lift of 1 | none; there is no lift to remove |

### Seconds, 42 test programs (stated feed F1000)

"Slot" is the length with the lower feed. The chip in the slot was at most 1.67 times the band top for a stepover of
0.1 D and 1.155 times for 0.25 D (a full slot; a Face row that is part of a slot has less). It is now 1.00. Stepover 0.6 mm is 0.1 D, and 1.5 mm is 0.25 D.

| Program | 0.6 mm: before | After | Slot mm | 1.5 mm: before | After | Slot mm |
|---|---|---|---|---|---|---|
| Square | 794.39 | 797.91 | 88.0 | 336.31 | 337.13 | 88.0 |
| Circle | 672.95 | 675.81 | 71.6 | 270.79 | 271.58 | 76.0 |
| Triangle | 558.99 | 562.13 | 78.3 | 229.47 | 230.20 | 78.3 |
| Island | 974.62 | 980.63 | 150.8 | 416.11 | 417.55 | 153.6 |
| Lobes | 912.90 | 916.44 | 88.5 | 391.63 | 393.29 | 177.6 |
| Square, 30 degrees | 1009.28 | 1013.79 | 112.2 | 412.11 | 413.37 | 121.4 |
| Lobes, 30 degrees | 1031.54 | 1040.00 | 213.1 | 440.76 | 442.19 | 135.4 |
| Face, offset 0 | 745.77 | 750.89 | 128.0 | 305.79 | 306.98 | 128.0 |
| Face, offset 1.5 | 817.11 | 822.47 | 134.0 | 337.70 | 338.94 | 134.0 |
| Face, offset 3 | 875.70 | 881.30 | 140.0 | 363.22 | 364.52 | 140.0 |
| Face, setup turned 90 | 900.13 | 903.89 | 94.0 | 366.89 | 367.76 | 94.0 |
| Zigzag, bottom, 0, 0 | 906.28 | 909.80 | 88.0 | 383.77 | 384.85 | 116.0 |
| Zigzag, bottom, 0, 30 | 1062.72 | 1067.82 | 126.9 | 437.10 | 438.57 | 138.9 |
| Zigzag, bottom, 90, 30 | 1032.62 | 1039.61 | 174.7 | 420.87 | 422.37 | 141.9 |
| Zigzag, top, 0, 30 | 1030.83 | 1039.29 | 213.1 | 439.83 | 441.66 | 182.3 |
| Zigzag, top, 270, 30 | 1022.11 | 1028.37 | 157.3 | 423.06 | 424.80 | 165.4 |
| Zigzag, top, 90, 0 | 829.68 | 833.70 | 100.4 | 354.84 | 355.79 | 100.8 |
| Zigzag, top, 90, 30 | 1038.06 | 1043.27 | 129.6 | 412.00 | 413.61 | 157.6 |

The largest change is +8.46 s (0.82 % of the cutting time), on the lobes at 30 degrees. The whole job time increases by
0.72 to 8.20 s, at most 0.71 %. The stop limit was 3 %. The Face rows for the offset 1.5 and for the turned setup
are the same on the top and on the bottom face.

In all 42 programs: 0 new header warnings, 0 places lost, and 0.00 mm above the slot feed in an independent replay.
The header line "feeds run ... of N cutting moves" changes, because the feeds and the count of moves change.

### Seconds, real jobs

| Set | Result |
|---|---|
| Speed gate, 22 programs | 18 byte-equal, 4 changed, 0 places lost |
| Board programs, 176 | 147 equal, 16 feed only, 0 moved, 13 do not load in any build |

| Program | Before | After | Slot |
|---|---|---|---|
| `zigzag_dense` | 458.53 | 458.83 | 366.9 mm, F1500 to F1470 |
| `zigzag_star` | 301.81 | 302.13 | 391 mm |
| `zigzag_wave` | 458.67 | 458.98 | 366.8 mm |
| `rivmap100_live_0925`, Face 5 | 1364.56 | 1365.08 | 110 mm, F2200 to F1871 |
| 16 `clip_2pocket_*` | - | +0.28 to +0.32 | 330 or 374 mm, F1000 to F986 |

I said before that the rivmap100 Face does not change. That was wrong: it changes by 0.52 s.

The four `a_fd_*` programs are byte-equal to 4b, so the rim check stays at 0. I did not run it again for 3g.

### Injections (each file restored and compared equal)

The sentry has 4 tests.

| Injection | Result |
|---|---|
| No `feed_cap` | 4 failed |
| Cap on the first row of each level only | 3 failed (the Face test passes: its slot is the first row) |
| Op feed in place of the unlifted feed | 4 failed |
| Slot parts from the order of the generator | 3 failed |
| Angle in the frame of the drawing | 3 failed ("the stage reads 0 of 114 level cuts as rows") |
| Block in the frame of the drawing | 4 failed |
| No cap on the rest parts (new, Q1) | 2 failed ("a piece of a split row at [45.429, 30.2, -3.0] runs at F1089, above F1000") |
| Stage off (before the change for Q1) | 4 failed |

The 90 degree Face cases do not find a wrong block. The 0 degree cases do.

### Test results on the final code

- `a_raster_feeds_its_slot_line_unlifted_g_zigzagslot`: `test result: ok. 4 passed; 0 failed`
- `a_pocket_feeds_its_slot_first_ring_unlifted_p23d`: `test result: ok. 4 passed; 0 failed`
- Core `--lib`, filters `g_zigzagslot` and `g_boardfeed`: `test result: ok. 5 passed; 0 failed; 3061 filtered out`
- 45 named core test files: 12 red tests, all in `green_gate_2026-12-23/triage.md`. Each has the same message with the
  stage off. `every_op_keeps_its_toolpath` is also red, on the base too (see the golden rows).
- Workspace clippy with `-D warnings`: exit code 0. `cargo fmt --all -- --check`: exit code 0.
- The release CLI is built from the final code. Only `.md` files changed after the build.

Not run: core `--lib` in full, viz `--lib`, cli, MCP (the lead runs them), and the core full gate.

### Changed test (Q2, for the operator)

`a_pocket_feeds_its_slot_first_ring_unlifted_p23d`, claim 4.

- Old: a zigzag Pocket has no cap. This documented the open gap.
- New (claim 5): in a zigzag Pocket, a row with a slot part has the cap, and a row with no slot part has none.
- Claim 4 keeps its other arm: a Pocket with no lift has no cap.
- Reason: 3g closes the gap.

### Golden rows for the bless stage

`every_op_keeps_its_toolpath` goes from 150 to 157 changes. Cause: the slot parts have the lower feed, and rows are split.

| Row | Changed fields |
|---|---|
| `pocket/zigzag` | gcode_hash to `f765b74a621be4d5`, moves_hash to `677f55756658778a` |
| `zigzag/fresh` | gcode_hash to `8f3fdd053bcf335f`, moves_hash to `677f55756658778a` |
| `zigzag/each_face` | gcode_hash to `c51e61c85068a5c6`, moves_hash to `957992de334f285f`, spans_hash to `9eff44041612bf07`, linear_count 144 to 147, move_count 273 to 276. The gcode and moves hashes were already different on the base. |

### Breaks

None in a file format or a public command. A program with a raster in fresh stock has more lines and a lower feed there.

## Limits

1. **Row-end corners.** At the corner of a row end, the chip of an angled raster is up to 1.665 of the band top (square
   at 30 degrees; it was 1.487 in the Python model). The lead accepted it: no feed goes above the op feed.
2. A slot part starts a small length sooner than the wood at the edge of the block, because the rule for the round end
   applies there too. The feed is lower than necessary on that length.
3. A raster on remaining stock keeps the op feed. The stage does nothing there.

## Open points

1. **Raster on remaining stock** (queue row 3i).
2. **The declaration in Suggest** (queue row 3i). See list C.
3. **The slot feed under the machine ceiling** (queue row 3j). The slot feed is the op feed divided by the lift. Where
   the 4000 mm/min ceiling holds the op feed, the slot runs slower than necessary. Example: D22 at 0.1 D has a chip of
   0.15 mm for a printed 0.2025 mm. The contour Pocket has the same fault.
4. **The first ring round an island** (queue row 3h): 39.4 mm at F1000 in the test part. Not repaired here.
5. **`declare_row_connector`** names a cut that the programs do not contain: I found no fed move from row to row. Not
   changed.

### List C: trial of the slot declaration in `OperationConfig::cuts`

The lead ruled for the present declaration. The trial is not in the tree.

- It removes the red planned rows "first slot chip max".
- It gives a deeper cut proposal:

| Tool | Depth now (mm) | Depth in the trial (mm) |
|---|---|---|
| D3.175 | 3.18; 4.43 | 4.98; 4.98 |
| D6 | 2.38; 3.09 | 3.41; 3.41 |
| D22 | 2.07; 2.18 | 2.42; 2.42 |

- It adds advisories to jobs with accepted Suggest values.
- The programs and headers are equal in 85 jobs.
- `cuts()` does not know the stock source. So the trial states a cap that a program on remaining stock does not have.
