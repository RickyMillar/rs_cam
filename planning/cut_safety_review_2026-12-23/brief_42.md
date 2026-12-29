# Brief: row 42, the planner stamps the entry that ships

Base: the commit of row 44 (`git log -1` when you start; `crates/` must be clean). One agent, one stage: step a and step b.
Read first: root `CLAUDE.md`, `crates/rs_cam_core/src/adaptive3d/CLAUDE.md`, `design_42_44_37.md` in this folder (section 2 "Row 42", steps a
and b; section 3 stage 3; section 4 "Row 42"; section 5; the evidence for row 42; the lead decisions at the end), and
`fix_44_report.md` (sections 9 to 12). The line numbers of the design are those of `b8c278402`; find the sites by name.

## The fault

The planner stamps an entry helix or ramp as a vertical column down to the level. The real entry can end higher, so the first moves of the cut
leave a wedge of wood that the planner does not see and that no finding names.

## The work

**Step a, part 1.** Move the emitter arm of `segments_to_toolpath` into the one writer `write_style_entry`, with no other change.
Gate: the six jobs and the 22 gate programs are byte-identical to the base. If not, stop: the copies differ in a way that the design does not know.

**Step a, part 2.** Point `core_entry_refused` and `stamp_emitted_segment` at the writer. Delete the copies. The entry stamps stay in the record of
row 44 (`stamp_planned_segment`). Only a peck ladder keeps the vertical envelope stamp. Send me one message with the numbers after this part,
and go on with step b without a wait if no stop rule is broken.

**Step b.** The finding `LeftStock::start_wedges`, read at the end of the plan from the record of row 44. Limit: the tolerance of the op.
No new code name and no new `LeftWhy` variant. The G-code must be byte-identical to step a, part 2.

## Proof

- The sentry and the injections 7 to 10 of the design, with the wedge box of `g_cpwedge` (64.8 mm3).
- Rapids and entries: no rapid meets wood, no entry goes down faster than its law, no new plunge of a tool that does not cut at its centre. Name
  each entry that becomes `NoCoreEntry` left stock, and the volume of its wood.
- The six jobs (`cut/59/jobs/`; `rest` and `front` at 0.2 mm, the others at 0.5 mm with `--feed-modulation off`), base and new: `tab44.py`,
  `cmp44.py` and `warn44.py` of `cut/44/` (copy them to `cut/42/`; do not change the originals). Base programs: `cut/44/ctr/`.
- The ring jobs of `cut/44/` (`ring.sh`, `ring44.py`): wood at the walls, base and new.
- Each new or lost warning, each new one confirmed with a replay.
- Planning time and peak memory of `front` and `rivmap100`, in alternating pairs.
- Gates: core `--lib`, all 3D Rough test files (`cut/44/tests.sh` holds the list), viz `--lib`, cli, mcp, core clippy with the three features,
  `rustfmt --check` of your files. Compare the reds with the lead logs of the base (`lead/chk_r44.log` and `cut/44/more/`).

## Stop rules

- Part 1 is not byte-identical.
- A rapid or an entry meets wood that it does not meet in the base.
- An op gets longer by more than 1 % or 20 s (the larger) AND more than half of the added time removes no wood. Added time that cuts wood is
  accepted: report it.
- The wood that stays goes up by more than 10 mm3 in a job, or a wall keeps wood that the base cuts (the ring jobs).
- The load over 2 ceilings goes up by more than 5 mm in an op.
- The planning time of `front` rises by more than 5 %, or its peak memory by more than 10 %.
- An expected value of a test must move: do not change it. Send me the value, the cause and the proof, at the end.
- No change of `link_footprint_ok` (row 62).

## Machine rules

One cargo job at a time, through `scripts/cargo_lane.sh`, with `timeout`. No commit. No removal of files that you did not make. Only YOU write in
`crates/` from your start to your last message: when you send that message, no job of yours runs any more and the tree holds your final version.
Keep a copy of your final files in `cut/42/final/`. Large files go to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/42/`; do not write in the shared
scratchpad under `/tmp`. Check the disk before a build (stop under 20 GB). Keep each Bash call short, split slow jobs in independent parts that run
at the same time if the memory permits, start long jobs in the background with a log, and give each `rg` a path. Do not start a job program while a
cargo job runs if the free memory is under 20 GB.

Report: `fix_42_report.md` in this folder, at most 200 lines. One message after step a, part 2, and one at the end or at a stop.
