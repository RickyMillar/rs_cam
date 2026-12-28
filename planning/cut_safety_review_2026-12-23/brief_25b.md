# Brief 25-B2: the descent rate is set on the move that ships

This brief replaces step 25-B of `design_23_25.md` and closes the speed part of rows 25, 27 and 28. Base: `5bf0ddb47` plus step 25-A.
The reason is in `fix_25_report.md`, sections 3 and 4: the planner step is not the move that ships, and a cap that closes the open cut moves the path.

## Decision

1. **Go back to 25-A.** `step_verdict` keeps the rules of HEAD (rules 1 and 2, and a cap only over the ceiling). Remove rules 3 and 4 of 25-B.
   The programs of this state are byte-equal to the base (you proved this).
2. **One owner of the descent rate, for each 3D Rough strategy.** The planner reads the wood; the emitter writes the feed.
   - `stamp_emitted_segment`, arm `Cut`: `fed` is the polyline that ships. **Before** the stamp, decide for each move of `fed` if it
     goes down into wood. Each cut passes here: the slice, the perimeter sweep, the waterline cleanup, the level contour, the complete
     level, and Contour Parallel.
   - Put the answer in the `Cut` segment (for example `Cut { path, descents }`; the implementer selects the shape). Do not split the segment.
   - `segments_to_toolpath_checked`, arm `Cut`: a marked move gets `min(open cap or feed, plunge_rate x length / |dz|)` as its feed and as its
     `feed_cap`. The other moves do not change.
   - The emitter and the stamp use the same function for the path, so the move numbers agree. Assert this in a test, not only in a comment.
     The emitter must not go wrong without a sound if the counts differ: then mark each descent of that cut.
3. **The wood read.** A move meets wood when a column that its swept disc touches stands over the cutter there (tip plus profile height) by more
   than the dexel allowance. The wood that an earlier part of the same cut removes does not count (`step_load_on` has this rule for one move;
   for a polyline, read move k after the stamp of moves 0 to k-1 if that is simple and cheap).
   Use the conservative column top, so that a rib narrower than one cell does not hide (the rule of `plan_entry`).
   Read only moves with a Z rate over the plunge rate. So a program with no fast descent pays no planning time.
4. **The trace.** `FeedCapSource::DescentRate3d` stays, with one `FeedCap` item for each run of marked moves. An item covers each capped move
   (`limits/sample.rs`). The emitter closes and opens the outer cap item in the annotations only. No segment changes.
5. **The plunge term of `capped_step_factor`** is then a second owner of the same rule. Try to remove it as a separate last step. Keep the removal
   only if no position moves by more than the cut tolerance on the five jobs. If not, put it back and say so.

A `Link` is not part of this change. Count the links that go down into wood over the plunge rate, and report the number.

## Not in this stage

The full slots of the perimeter sweep at full feed (row 27, load part). No position changes. No other operation.

## Stop rules

1. With the F words removed, a point moves by more than the cut tolerance, or the number of moves of the planner output changes.
   Post-planner merges (`condition.rs`, `arcfit.rs`) stop at a cap boundary, so the exported move count can rise. That is permitted inside the tolerance.
2. Claim 1 still finds a fed cut move in wood over 0.5 mm that is over the plunge rate, on the shelf, and the cause is not a link or an entry.
3. The added fed time is over 23 s (shelf), 54 s (`riv2_geo`) or 102 s (`riv8_geo`).
4. The planning time of the Wanaka back or of rivmap100 rises by more than 2 %.

## Proof

- Sentry `a_descent_into_wood_holds_the_plunge_rate_g_dropfeed.rs`: claim 1 on **all** cut moves (slice, sweep, cleanup), for Geodesic
  Adaptive and for Contour Parallel. Claim 2: a cap of `DescentRate3d` on a move that removes nothing is a defect; the conservative read can give
  some at a cut edge, so state the limit of the claim from the cell size, not from the result.
- A test that the marked moves and the emitted moves agree, with a drape and with a chord lift that add points.
- Injections, each with `cmp` after the restore: (1) the emitter ignores the marks; (2) the read uses the planner path and not `fed`; (3) the read
  comes after the stamp; (4) the wood read always says yes (claim 2); (5) Contour Parallel does not pass the mark.

## Measure

Same jobs and same tables as `brief_25.md`, with the split wood / wood to 0.5 mm / no wood, and `nc-time`. Give the fed time also for three wood reads:
conservative top (the decision), cell-centre top, and no read (each fast descent). The lead selects again if the difference is large.
Add: the front side of the Wanaka job if it has a 3D Rough, and the count of links of the section above.

## Files

Those of `brief_25.md`, plus `adaptive3d/path.rs`, `level_contour.rs`, `complete_level.rs`, `centre_clip.rs` (matches on `Cut`),
`compute/annotate.rs` only if item 4 needs it, and `every_wide_step_has_a_named_source_p22a.rs`.
Rewrite `fix_25_report.md` for the final state; keep the reason for the refused 25-B in one short section.
