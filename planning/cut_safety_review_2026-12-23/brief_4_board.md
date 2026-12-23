# Brief: repair 4, no rapid goes below the stock bottom (C-8, G-BOARDRAPID)

Status: done, see `fix_4_board_report.md`. The lead changed the law after the first version: a rapid may go below the
bottom where the same op cut before. The final text of the law is in the report. Finding: `findings_C.md` C-8. Design: `refute_C.md` 1.

## The fault

The air-cut filter reads each place outside the stock as air at every depth. For an op with `from_remaining_stock`
it changes a fed entry to a `G0` that ends below the stock, in the board.

## The law

Below the stock bottom (`TriDexelStock::stock_bbox.min.z`) the board can stand. No stage reads that space as air, and no
stage writes a rapid that ends in it or goes through it. A pass at the exact stock bottom does not change (strict compare).

## The lead's check of the two open points (code read, not measured)

- `rapid_to_entry_top` (`dressup/entry_descent.rs`) has no copy of the off-grid rule: off the grid the read is `None`, the top is
  the nominal stock top, and the rapid stops above it.
- But `clearance_scan` (`dexel_stock/mod.rs`) returns `top - height_at_radius(r)`. When the tool centre is outside the grid and
  only the rim of a ball, V or tapered tool is over it, this value can be BELOW the stock bottom. Three readers use it for a
  rapid or an air answer: `rapid_to_entry_top` (through `OwnStockReplay::material_top`, check it), the entry descent split
  (`z_profile` in `dressup/mod.rs`), and `sample_is_air_for_tool`.
- So decide by measurement where the one owner of the limit is. First choice: one method on `TriDexelStock` that says
  "a tip at this Z is below the stock bottom", read by these three places. Do not write the compare three times.
- `clearance_bounds_for_profile` feeds the live rapid check. Do not change its answer in this stage; report what it says today
  for a rapid that ends below the stock bottom.
- Still open, measure it: `stock_bbox` and the move are in the same frame for a turned setup.

## Proof

- Sentry, red first: profile that leaves the stock on one side, floor 2.0 below the stock, `from_remaining_stock`: no `G0` ends below
  the stock bottom. Cases: ramp, helix and no entry; a drill beside the stock; a V-bit or tapered ball at the stock edge; a turned setup.
- A control: a pass at the exact stock bottom gives the same bytes as before.
- Injections: compare with `max.z`; test only the target and not the path; remove the limit in each reader, one at a time.
- Finding's scripts: `t26.py`, `t30.py`, `t32.py`, `t33.py`, `t35.py` in the scratch folder `cut/C` of the lead.

## Speed condition (operator)

A repair adds machine time only for useful cutting. Here a rapid below the stock becomes a feed. Keep the rapid down to the
clearance above the stock bottom, and feed only below it. State the added seconds for each job. The speed gate must not change
for an op that stays above the stock bottom.
