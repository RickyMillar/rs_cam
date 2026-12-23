# Brief: repairs 4b and 3g, two feeds that are too fast (G-BOARDFEED, G-ZIGZAGSLOT)

Status: ready. It starts after the commit of repair 6a. Sources: `fix_4_board_report.md` ("Feed in the board"),
`fix_3b_arc_feed_report.md` ("Open points of 3e and 3f", 1).

## 4b: a cut in the board beside the block (G-BOARDFEED)

**The fault.** `stock_under` (`dressup/feedopt.rs`) makes the stock of the feed optimisation from the block. The block ends at
its bottom and at its sides, so the pass reads the board as air. Measured by the agent of repair 4: a fresh Profile, stated
feed 1000, runs at 3000 mm/min on 34.7 of 49.0 mm beside the block, 3 mm below the bottom.

**The law.** It is the law of repair 4: the space below the stock bottom is unknown until this op cuts it. The feed
optimisation reads unknown space as wood. A lift needs a proof of air.

**The design.** No new rule in the reader. The stock that the pass cuts holds the board:

- When a fed move goes below `block.min.z`, the grid goes down past the deepest move and out past the swept box, not only to
  the block. A column over the block is full to the block top. A column beside the block is full to the block bottom.
- The pass cuts this stock along the path, as it does now. So a second pass in the same slot of the board gets its true lift.
- When no fed move goes below the bottom, the grid is the grid of today: byte-equal programs.
- The cell cap of a transient grid stays. Give the size of the grid and the time of the stage before and after.

**Measure first.** A level that is fully below the bottom, in the own slot, over the block: does the pass read an empty grid
there and go to the ceiling? The table of the report says 1000 mm/min "with full stock above", but its levels can differ from
this case. Use levels at Z-24 and Z-27 for a bottom at Z-24, and print the feed of each level.

## 3g: the first line of a Zigzag is a full slot (G-ZIGZAGSLOT)

**The fault.** A raster cuts its first line with the full tool diameter in wood, at the op feed. The op feed holds the chip
thinning lift for the stepover. At a stepover of 0.1 D the chip is 1.67 times the top of the band. A contour Pocket feeds
its first ring at `UnliftedFeed::of_slot_ring` and holds it there with `Move::feed_cap` (P23d, operator ruling 2026-11-10).
The doc of `of_slot_ring` names the Zigzag line as an open item.

**The design.** The same owner and the same mechanism: the op declares the cut (`OperationConfig::cuts`), the generator gives
the feed and the cap, Suggest prints it. No second formula.

- The rule for a slot line is its cover, not its index: a part of a line is a slot where no earlier line of the same level
  lies one stepover beside it. In a part with an island or two lobes a later line can start a new slot. Use the lines
  themselves. If the split of a line adds moves, cap the full line and state the seconds.
- Users of the raster: Zigzag, the zigzag pattern of a Pocket, Face, the clearing of V-carve and Inlay
  (`ops/zigzag.rs` callers). State for each one if its first line is a slot. A Face line starts beside the block, so
  measure its width; do not guess. Change only those with a proved slot.
- A last finish ring or a raster on remaining stock: state what the current rule does. Do not extend the repair to them.

## Speed condition of the operator

"the fixes shouldnt really slow down any cut. only if its useful cutting." A slower feed in a full slot protects the tool, so
it is allowed, but the operator sees the seconds. Give a table per toolpath: before, after, the length of the slot, the chip
before and after in units of the band top. A toolpath with no slot line and no cut below the bottom keeps its bytes.

## Proof

- Sentry `the_board_is_wood_for_the_feed_g_boardfeed`: a Profile that leaves the block, 3 mm below the bottom: no fed move in
  uncut board above the stated feed; a second pass in the cut board slot gets a lift (the repair does not remove all lifts);
  a job with no cut below the bottom has equal feeds. Red on the base.
- Sentry `a_raster_feeds_its_slot_line_unlifted_g_zigzagslot`: a square, a part with an island, a part with two lobes. An
  independent replay in the test finds the slot lines from the path alone. Red on the base. Also with the feed optimisation
  on: it must not lift the slot line.
- Injections: the board columns at the block top; no board columns; the grid not extended to the side; the first line only;
  no `feed_cap`; the op feed in place of the unlifted feed.
- The speed gate and the 91 board programs, before and after. The rim check of the lead (`lead/cut/lead/eng/rim2.py`) stays 0.
- Known red tests: `planning/green_gate_2026-12-23/triage.md`. Goldens of raster ops can move by feed only: list each one.

## Rules

As in `brief_6a_header.md`: no commit, one cargo job at a time, long runs in parts of less than 10 minutes, report file
`fix_4b_3g_feeds_report.md`. Two parts, 4b first. Stop if a move changes its place, or if a stage takes more than 3 % of the
job time.
