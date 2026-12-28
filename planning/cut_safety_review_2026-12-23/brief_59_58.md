# Brief: a Bore and a lead hold the plunge rate (rows 59 and 58)

Base: the commit of row 55 (`git log -1`). Read first: root `CLAUDE.md`, the `CLAUDE.md` of `dressup/`, `feeds/` and
`ops/`, `fix_55_report.md`, and `EntryDescentLaw` in `dressup/entry_descent.rs`.

## The faults

**Row 59, Bore.** `generate_bore` gives the kernel `op.entry_feed_rate()` as the helix feed. Suggest makes that feed for
the slope of `feeds::ramp::resolved_entry`, and for a Bore that is the entry angle of the DRESSUP. The Bore does not use
that entry. It cuts at its own `pitch` on the centre radius of the hole. A hole a little larger than the tool is steep:
6 mm tool, 8 mm hole, pitch 2 mm gives 17.7 degrees. I read this in the code; I did not measure it.

**Row 58, leads.** `hold_lead_chords` lifts lead points over the model. The move after a lifted point can go down
steeply. The lead-out goes at the cut feed when no lead-out feed is stated, and a lead-in with a stated feed has the same
gap. `EntryFeedRule` holds only moves within 15 degrees of vertical.

## Step 1: measure, before a change

- Bore: the Z rate for tools of 3, 6 and 18 mm in holes of 1.1, 1.3 and 2 times the tool, at the default pitch and at two
  times the default, with the feeds that Suggest gives in oak. Compare with the plunge rate. Use the real export door.
- Leads: over the 6 jobs of `cut/27/jobs/`, the 22 gate programs and the front of the Wanaka copy: how many lead moves go
  down faster than the plunge rate, their length, and the wood that they take. `cut/55/leadchk/{flat.py,wood.c}` is a
  replay that reads only G-code (flat tool). State which jobs have leads at all. If no program has one, build a small case
  over a ridge: `dressup/tests.rs` near line 3935 has the shape.

## Step 2: the repair

- Bore: the helix of each hole goes through the law of row 55: `max(plunge rate, ramp feed x sin(min(planned, stated)))`,
  with `EntryRampFeed::of_entry` for the stated slope. One owner of the law: share it, do not copy it. The slope is
  constant in one hole, so one hole has one feed. The planned slope is the pitch that ships (whole turns), on the radius
  that ships.
- Leads: a lead move that goes down holds the plunge rate (`descent_feed`), and gets the `feed_cap`. A flat lead and a lead
  that goes up do not change. A lead has no stated slope, so the limit is the plunge rate.
- If the measure of leads shows no wood in such moves on any program, repair it all the same when the cost is below 1 s for
  each job: a small stock error must not make a fast descent into wood.
- The path does not change.
- Not in this stage: `finish/pencil/emission.rs` and `optimize_entry_descents` (12 degrees at most).

## Proof

- A session test for the Bore (through the export door): each fed move of a steep hole holds the limit, and a hole whose
  slope is below the stated slope keeps the full ramp feed. A session test for a lifted lead. Injections: no law for the
  Bore, no law for the lead-out, no law for the lead-in, no `feed_cap`. Each goes red; restore each file (`cmp`).
- Six jobs and 22 gate programs against the base CLI: same points, same rapids, no faster move, and the added time in
  wood and in air. Name the test values that move and the reason. Change no expected value without a line in the report.
- Gates: core `--lib`, the test files with `bore`, `lead`, `entry`, `row55`, `opgolden` in the name, core clippy,
  `rustfmt --check` of your files. The lead runs the full check.

## Stop rules

- A position or a rapid changes (an arc split below the fit tolerance is accepted), or a move gets faster.
- A job gets more than 20 s longer, or the added time in air is above 2 s.
- The repair needs a change of a file format or of a parameter.
- A red test that is not known (`fix_27_report.md` section 6, `fix_55_report.md` section 7) and that is green with your
  change switched off.

## Machine rules

As in `brief_55.md`. One cargo job at a time through `scripts/cargo_lane.sh`, with `timeout`. No commit. Large files go
to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/59/`. Keep each Bash call short, start long jobs in the background with a
log, and give each `rg` a path.

Report: `fix_59_58_report.md` in this folder. One message at the end, or at a stop rule.
