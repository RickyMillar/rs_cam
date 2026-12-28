# Brief: row 56, the load read of a Geodesic Adaptive step sees a full slot as a light cut

Base: `git log -1` when you start (the commit of row 6d or later). Read row 62 of `QUEUE.md` too: part A also says if its link has the same cause. Read first: root `CLAUDE.md`, `crates/rs_cam_core/src/adaptive3d/CLAUDE.md`,
`fix_27_report.md` (section 4 and the text on `shipped_loads`), and in `adaptive3d/clearing.rs`: `step_verdict`,
`capped_step_factor`, `shipped_loads`, `step_load_on_with` and the call of `step_load` in the slice loop.

## The fault

`step_load_on_with` samples a step each half cell. At sample `k` a cell that an earlier sample passed counts only to the
Z of that sample. So each sample after the first sees only the wood of the last half cell of travel. In half a cell,
some lateral strips hold no cell centre. `chip_load_fraction` adds nothing across a gap. So a full slot in solid wood
reads 0.03 to 0.58, not 1.0.

The first sample of a step has no earlier sample. It reads the full width when the wood behind it is not stamped (an open
run), and too little when it is stamped (the step after a capped or a closed cut).

Two results: `step_verdict` can answer `Cut` for a step over the ceiling, and `capped_step_factor` can give a cap that is
too high. Both let the tool take more than one pass load at the full feed.

## Part A: measure, before any repair

1. Add a second read beside `step_load`, behind `test-support` or in a scratch patch that you remove: the same samples,
   but a strip keeps its deepest value over the last `LOAD_WINDOW_CELLS` (2.0) cells of travel. This is the window that
   `shipped_loads` uses, and there each strip gets a cell at each heading.
2. Prove the second read first: solid wood, full slot, the wood behind the tool stamped, 0 to 90 degrees in steps of 5,
   cells of 0.25, 0.5 and 1.0 mm, bits of 2, 6 and 18 mm. Give the lowest and the highest value of both reads.
3. On the six jobs of `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/59/jobs/` that hold a Geodesic Adaptive op, count
   the steps and the mm where the verdict or the factor differs. Give each class: `Cut` to `Capped`, `Cut` to `Split`,
   a lower factor, and any change to a HIGHER feed.
4. For the 20 worst of those steps, compute the true load from the emitted program with a replay that does not use
   `step_load` or `shipped_loads` (0.1 mm cells; `lead/cut/55/leadchk/` holds an example). State how many are real.

Stop after part A and send me the numbers if one of these is true:
- no step changes on any job (then the row closes as a note),
- the changed steps are over 1 % of the cutting length of a job,
- fewer than half of the 20 worst steps are over the ceiling in the replay.

## Part B: the repair, if part A does not stop you

- One window law for both reads. `LOAD_WINDOW_CELLS` stays its one owner. No second constant and no second strip loop if
  a shared function can do the work.
- The `StepRead` rules do not change. Only the read changes.
- `step_load_on` has a second reader (the contour on each level, C4). Say what changes there.
- The planning time of `riv2_geo` and `riv8_geo` rises by 2 % at most.

## Proof

- A sentry with the name `a_step_load_reads_a_full_slot_at_each_heading_row56`: the table of part A, step 2, and one
  session test that goes red with the old read.
- The six jobs and the 3D Rough gate programs (`lead/cut/speed/`), before and after: time for each toolpath, rapids,
  wood that stays (largest depth and volume), and the count of moves over the ceiling in the replay.
- Known reds: `fix_59_58_report.md` section 5 and the lists that it names.
- Gates: core `--lib`, all 3D Rough test files, viz `--lib`, core clippy, `rustfmt --check` of your files.

## Stop rules

- A job gets more than 60 s longer, or more than 2 s longer in air.
- More wood stays than before at any place (over 0.05 mm).
- A new entry plunge or a new lifted link where the replay shows no overload.
- An expected value of a test must move. Send me the value, the cause and the proof.

## Machine rules

One cargo job at a time, through `scripts/cargo_lane.sh`, with `timeout`. No commit. Large files go to
`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/56/`. Keep each Bash call short, start long jobs in the background with a
log, and give each `rg` a path.

Report: `fix_56_report.md` in this folder. One message at the end, or at a stop.

## Lead decisions, 2026-12-29 (after part A, `fix_56_report.md`)

1. Part B goes on. The read: "win" in both readers, or "win+" in the step decision with "win" in the C4 run factor, if it
   leaves less length over 2 ceilings and no toolpath gets more than 10 s longer than with "win".
2. The rule "more wood stays at any place" is replaced. For each job: the total volume that stays goes up by 1 mm3 at most;
   the new wood deeper than 0.2 mm has no larger volume than the wood deeper than 0.2 mm that goes away; the island and
   thin wood findings do not go up. The reason: a changed stamp always moves some wood.
3. The overload that no read finds (section 7 of the report) gets a diagnosis only, and then a row of its own.
