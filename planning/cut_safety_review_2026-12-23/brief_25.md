# Brief 25: a descent into wood holds the plunge rate (steps 25-A and 25-B)

`design_23_25.md` is the contract: sections 2.2, 3 (steps 25-A and 25-B), 4.2 (claims 1 and 2, the unit test, injections 1 to 4), 5 (rules
3, 4 and 5), E4 to E8 and the lead rulings. The limit is L1, the plunge rate. Do not build 25-C (row 27) or the Contour Parallel part
(row 28). The base is the commit of row 34 stage 1. The line numbers of the design are old: `let large_z = match ctx.step_split` is at about
`clearing.rs:4819`, `capped_step_factor` at 1526, `FeedCapSource` in `adaptive3d/mod.rs:593`.

## Files you own

- `crates/rs_cam_core/src/adaptive3d/clearing.rs`, `mod.rs`, `tests.rs`, `CLAUDE.md` (limit 4000 characters)
- `crates/rs_cam_core/src/compute/catalog/cuts.rs`, and each `match` on `FeedCapSource` that the compiler names
- `crates/rs_cam_core/src/machine/kinematic_utilization.rs`: only the doc sentence of lead ruling 3
- `crates/rs_cam_core/tests/a_descent_into_wood_holds_the_plunge_rate_g_dropfeed.rs` (new)
- `planning/cut_safety_review_2026-12-23/fix_25_report.md` (new)

## Order

1. 25-A: extract `step_verdict` with the rules of today. The gate programs and the named goldens are byte-equal against the base. Not one byte
   moves, or you stop.
2. 25-B: rules 3 and 4, and `DescentRate3d`. Only feed values change: compare the positions of each program with F words removed. A changed
   position is a stop (rule 5).
3. Sentry, unit test, injections. `cmp` proves each restore.
4. Measure (below), then the test groups, then the report.

## Measure

The operator decides on these numbers before the commit, so they must be exact.

| Job | Report |
|---|---|
| shelf, `riv2_geo`, `riv8_geo` (`S/r25/`, `S` = `~/.cache/rs_cam_lead_scratch_2026-12`) | fed time and `nc-time` before and after, number of capped moves, highest Z rate into wood before and after |
| The stored rivmap100 job (Contour Parallel) | the same; 0 change is expected until row 28 |
| The 6 mm rest rough and the 18 mm rough of the Wanaka back (a copy, as in `lead/cut/34s1/`) | the same |
| The gate programs | which differ, and the time of each |

For each job also give the split of the added time: moves that meet wood, and moves that meet none. Added time on a move that meets no wood is a
defect (claim 2). The stop limits of rule 4 hold for the three jobs of the design.

For `riv8_geo` also give the added time by descent angle: under 5, 5 to 20, 20 to 45, over 45 degrees. The lead uses this if the operator refuses
the cost at a large Depth/Pass.

## Known reds, machine rules, report

As in the message of the lead. `p22f2` is a target of this row: read E4, last item, and do not report a width repair. Bless nothing, commit
nothing.
