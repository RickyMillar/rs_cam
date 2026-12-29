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

## Lead decisions, 2026-12-29 (after the stop, `fix_44_report.md`)

The record stays: the four parity tests are green, and the planner reads the stock that ships. No commit yet. This stage continues with a
diagnosis and one repair attempt.

**Step 1, diagnosis (no change of the product code).**
1. Give each stretch of the 32 s (`rest`, Back rest) and the 16 s (`riv2_geo`) without wood a pass name: the main rings, the level contour, the
   region wall pass, the strip pass, `complete_level`, the waterline cleanup, a link or an entry. Use the debug marks, or a scratch log at the push
   of the segments. Do the same for the stretches that only the old program has. Table: pass, seconds old, seconds new.
2. For the pass with the largest growth, print the cells that trigger it: the mean top, the 16 sub-sample tops, the floor
   (`level_floor_z`), and if the tool can reach the cell. State how many triggers no later pass clears (the same cell again at the next pass or level).
3. Hypothesis of the lead, to be proved or refuted: `cell_has_material` compares the MEAN top of a cell with the floor at the CENTRE of the cell,
   plus 0.01 mm. A rim cell beside a wall holds wood that the tool cannot reach. The old blend wore it down below the limit. Now it stays
   above the limit, and each pass goes there again.
4. Trace the new wood of `riv8_geo` (+22.3 mm3, islands 33 to 37) and the 6 s part of Back rest that has wood, to a pass in the same way.
5. The cells that stay below the replay (3, 19, 25 cells): run `riv2_cp` with the arc fit off and with all dressups off. State if the number goes to 0.

**Step 2, one repair attempt, only if step 1 names a trigger.** If the hypothesis is true, the candidate is: the material test reads the wood at the
point of its floor, the cell centre, from the record (the four sub-samples round the centre), not the cell mean. One owner: `cell_has_material`.
No new constant. If another trigger is the cause, propose the repair to me first.

**Limits for the result, against the base:**
- Back rest and `riv2_geo`: at most 5 s more on moves without wood. More time on moves that cut wood is allowed up to the limits of this brief.
- Wood that stays: the rule of `brief_56.md`. One exception: the strip of `rest` at X 520.2 to 520.5 (82.1 mm3) does not count, because the base
  removed it by chance and leaves the same strip on Y 130 to 250. Give the numbers with and without it.
- `front` over 2 ceilings 85 to 87 mm: allowed. Over 1.5 ceilings must not go up.
- The planner cells below the replay: allowed if point 5 shows that a stage after the planner is the cause.

Then complete the proof list: 3D Rough test files, viz `--lib`, `rivmap100`, move 31339 of `rest`, and the replay of the `shelf` envelope warning
(206 % to 634 %: is the load real, and did the base cut the same place?).

## Lead decisions 2, 2026-12-29 (after the diagnosis)

1. Build the proposal as the one attempt: one owner gives the wood of a cell to `standing_cells`, `wall_read` and `StripTops::new`: the highest of
   the four sub-samples round the cell centre where the record knows them, else the read of today. An `Unknown` sub-sample is not a known height:
   the read of today applies then. The reason in the doc: the floor and the centre rule of `StripTops` are at the cell centre, so the wood is read
   there too; a sliver that does not reach the centre is thinner than half a planner cell. No new constant.
2. The rapid floors, entry floors, `step_axial_depth`, `meets_wood` and each other read that keeps a rapid or an entry out of wood stay on the
   conservative top. State in the report that no such read uses the new owner, with the list of its callers.
3. The attempt stays in the tree if all of these are true, against row 44 without it:
   - Back rest: at least 20 s less on moves without wood;
   - no op gets more than 2 s longer;
   - the total wood that stays goes up by at most 10 mm3 per op, and no new place of it stands more than one Depth/Pass above the floor;
   - the load over 1.5 and 2 ceilings does not go up.
   If one is false, take the attempt out. Row 44 is then complete WITHOUT it, and I accept its added time: the passes go to real wood.
   In both cases there is no second attempt and no further stop for time, for the 5 s rule or for `riv8_geo` (+22.3 mm3 accepted: median
   0.44 mm, highest 1.32 mm, the island area is the same).
4. The cells below the replay are accepted: the rounding of the G-code to 3 decimals explains `riv2_cp`, and all cells of Back rest over
   0.05 mm hold 0.17 mm3.
5. Then complete the proof list of the brief, and the replay of the `shelf` envelope warning. A sentry for the new owner, if it stays: a cell
   with a sliver at its edge gives no strip cell; the same cell with wood at its centre gives one.
6. Update `adaptive3d/CLAUDE.md` and `dexel_stock/CLAUDE.md`: replace text, do not go over 4000 characters.

## Lead decisions 3, 2026-12-29 (after the red ring sentry)

Option (a): the attempt goes back in. My rule of "Lead decisions 2", point 3 was wrong: it compared with row 44 alone, and row 44 alone leaves
wood at walls (a wall line lifted by the mean of a sliver, up to +352.6 mm3 and 5.64 mm). Against the base, with the attempt (`tab44.py base ctr`,
`cmp44.py base r44 ctr`, repeated by the lead): `rest` +0.9 s in total (Back bulk +18.7, Back rest -17.8), Front bulk +6.3, `riv2_cp` -5.2,
`riv2_geo` +77.3 (36.6 on moves with wood, 34.4 without; 73.8 mm3 less wood stays), `riv8_geo` +3.5, `shelf` +0.9. The load over 1.5 and 2
ceilings changes by at most 2 mm. The time of `riv2_geo` is accepted. No further attempt, and no tuning.

To report: what is the new wood of `rest` that stands 7.5 mm high at (510.45, 132.15): its width, length and volume, and which later tool meets it.

## Lead decisions 4, 2026-12-29 (after the final report)

1. The rows of the one-pass test (`sweep wall`, `boundary center`, `small, core`, `slot 6 mm, remaining`) are accepted. Load replay of the lead on
   0.2 mm columns, fed path over 1.5 / 2 ceilings and the highest load, base to final: `small, core` 0 / 0 mm, 1.39 to 2 / 0 mm, 1.63;
   `small, centre cutting` 34 / 0, 1.87 to 14 / 0, 1.80; `boundary center` 15 / 0, 1.76 to 14 / 0, 1.76; `sweep wall` 51 / 29, 3.86 to 53 / 30, 3.86;
   `slot 6 mm, remaining` 3 / 0, 1.70 to 3 / 0, 1.70. The deep places are strips 0.5 to 1 mm wide. The slot of the tool diameter: the same rough on
   fresh stock leaves the complete slot too, and `rough_left_stock` names it.
2. `p22b` replays with `simulate_toolpath`. The Helix case of `g_boardrapid` has Depth/Pass 3: at 4 the op has one entry only, above the bottom.
3. The 29 mm over 2 ceilings of `sweep wall` are the straight plunges that the case asks for, in the base too. The one new place is 1 mm long
   (move 3134, 2.99 times the pass load at the full feed). No real job shows such a new place, so it is accepted.
