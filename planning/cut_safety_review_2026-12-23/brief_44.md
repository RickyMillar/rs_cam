# Brief: row 44, the planner keeps one sub-sample record for the op

Base: the commit of rows 51 and 37 (`git log -1` when you start; `crates/` must be clean).
Read first: root `CLAUDE.md`, `crates/rs_cam_core/src/adaptive3d/CLAUDE.md`, `crates/rs_cam_core/src/dexel_stock/CLAUDE.md`,
and `design_42_44_37.md` in this folder: section 2 "Row 44", section 3 stage 2, section 4 "Row 44", section 5, the evidence for
row 44, and the lead decisions at the end. The design is accepted. This stage holds row 44 only, not row 42.

## The fault

Each planner stamp ends the sub-sample record of the grid. So each stamp blends alone, and many short stamps of one curved cut
leave `(1-f)^n` of the wood in a cell that the tool cuts only in part. The planner then reads up to 2.5 mm less wood than the
simulation at the rim of a curved cut.

## The work

1. Build the design. The line numbers of the design are those of `b8c278402`; find the sites by name.
2. In the same change, correct the doc comment of `step_load_on_with`: the clearance also drops wood at the floor.
3. The planner stamps run in more than one place. Before you edit, list each stamp on the planner stock (Contour Parallel, Geodesic
   Adaptive, Agent Search, waterline cleanup, border clear, boundary clear) and say for each one if it is inside the record.
   A clone or a snapshot of the planner stock must keep the record or state why it does not.
4. The record costs memory and time. Measure both for `front` and `rivmap100` (planning seconds, peak RSS).

## Proof

- The sentry and the injections 4, 5 and 6 of the design.
- An independent check that the new planner stock is nearer to the replay: for `rest`, `riv2_cp` and `riv2_geo`, the count and the
  largest value of the cells where the planner stock is below the replay by more than 0.05 mm, before and after.
- The six jobs (`lead/cut/59/jobs/`; `rest` and `front` at 0.2 mm, the others at 0.5 mm with `--feed-modulation off`) and the 22
  gate programs, before and after. For each toolpath: time, cutting length, rapids, links, entries, feed caps.
  Base programs: `lead/cut/59/r56/*.nc`, `lead/cut/speed/g_r64/*.nc`; base CLI: `lead/cut/speed/cli_r64`.
- The time split: seconds on moves that remove wood, and on moves that do not.
- The wood that stays: rule 2 of the lead decisions in `brief_56.md`.
- The load over the ceilings, with the replay of `fix_56_report.md`: it must not go up over 1.5 and 2 ceilings.
- Each new or lost warning of the six jobs, each new one confirmed with a replay. Report move 31339 of `rest` (row 62).
- Gates: core `--lib`, all 3D Rough test files, viz `--lib`, core clippy with the three features, `rustfmt --check` of your files.
  Give the base result of each red test. Known reds: `fix_51_37_report.md` section 4 and `fix_56_report.md`.

## Stop rules

- An op gets longer by more than 1 % or 20 s, the larger one: split the time and ask me.
- More than 5 s of added moves that remove no wood, at any size.
- A planner cell is below the replay after the repair, a rapid meets wood, or the wood rule fails.
- The planning time of `front` rises by more than 5 %, or its peak memory by more than 10 %.
- An expected value of a test must move: send me the value, the cause and the proof. Do not bless a golden file.

## Machine rules

One cargo job at a time, through `scripts/cargo_lane.sh`, with `timeout`. No commit. No removal of files that you did not make.
Large files go to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/44/`; do not write in the shared scratchpad under `/tmp`.
The disk has about 40 GB free: check it before a build. Keep each Bash call short, start long jobs in the background with a log,
and give each `rg` a path. Do not start a job program while a cargo job runs if the free memory is under 20 GB.

Report: `fix_44_report.md` in this folder. One message at the end, or at a stop.
