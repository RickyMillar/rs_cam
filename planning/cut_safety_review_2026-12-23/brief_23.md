# Brief 23: the rapid check reads known wood at the tool rim

Contract: `design_23_25.md`, sections 2.1, 3, 4.1, 5 and the lead rulings, for row 23 ONLY. Rows 25, 27 and 28 are later
stages: do not touch `adaptive3d/`.

Add cause A of `fix_16k_22_report.md` (a false strike): a sample cut down to the ray bottom holds no wood, also for a tip
below the block. Repair it in the same owner of the footprint read, with a red test first. This is a removal of a false line, so
prove also that a true strike at the same depth still gives a line.

Cause B of the same report: a sample that the running toolpath cut reads its cut, also when that is over the record base. Repair it
in the same place if the red test shows it on HEAD. If it needs more than the footprint read, stop on B and report.

The parked patch of row 16k is not a part of this stage. Read it only to repeat the false lines of cause A: apply it to no
file of the repository.

## Measure and report

1. The silent true contacts of the design at a 0.5 mm and a 0.2 mm cell: 24 and 2 before, 0 and 0 after.
2. Each new and each gone rapid or undecided line, for each gate program that simulates and for the board programs of the
   design. For each new line prove with an exact replay that wood is there. One false line is a stop.
3. The gate programs against `g_s342`: only comment lines can differ, no move, feed or rpm.
4. The simulation time on `rivmap100` and the largest board job, the median processor time of five runs
   before and after. Stop rule 2 of the design holds: more than 1 %.

Base: HEAD plus the uncommitted, finished repair of row 43. The "before" CLI is `cli_s342`. Line numbers of the design can
have moved: find each site by its name. Machine rules, known reds and report form: `brief_warn_s1.md`. Scratch `lead/cut/23/`.
Report `fix_23_report.md`. Bless nothing, commit nothing.
