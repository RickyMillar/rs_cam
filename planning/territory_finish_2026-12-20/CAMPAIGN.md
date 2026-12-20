# Campaign: each bit finishes only its own territory (opened 2026-12-20)

## Question (operator, 2026-12-20)

"In my head the sea parts will always make sense to do with a larger bit." Today the planner's tier 0
(the big bit) has no boundary: it finishes the whole relief. Tier >= 1 then finishes again the regions
the big bit cannot shape (`planned_tier_regions`). On a dense-valley relief the land is finished twice.

## Evidence at the start

Benchmark: `planning/fixtures/nz_wanaka_wide/` (setup "3 Front", keep-through 20).
Sweep tables: `planning/rivmap_block_job/wide_finish_sweep_2026-12-19/RESULTS.md` (batches a-g).

- R1 alone (one tier, max depth auto): front 244.1 min; over 0.2 mm 4198 mm2; over 0.5 mm 490 mm2.
- R2 -> R1 (both auto): R2 tier 115.7 min (whole board), R1 tier 105.6 min; front 263.1 min.
- No owned ladder (R3, R2, R1.5, R1, R0.5) beats R1 alone in time or in surface at the 0.2 mm cell.
- The sea is 34 313 mm2 (27 % of the 127 926 mm2 relief), tip Z 13.0-15.9 mm (p5-p95). The R1-alone
  finish spends 28.4 of its 176.3 min of fed time over the sea (16 %, feed time only, no acceleration;
  script `sea_share.py` in this folder).
- On nz-wanaka-21 (more open ground) the planner with a whole-board big ball won 12 % against the hand
  R1 recipe (`planning/multitool_2026-11-26/ROADMAP.md` line 55).

## Hypothesis

H1. A big bit that finishes only open ground (the sea, wide valley floors, flats), and an R1 that finishes
the rest from the rough, beats R1 alone on this relief, in time, with no worse surface.

The risk: the R1 territory then starts from the 4 mm rough steps, so its extra cuts (max depth auto) grow;
the border between territories can leave a step line.

## Stages

1. Measure by hand-built variants (CLI only, no code): tier 0 bounded to the sea (and to the sea plus
   open ground), the R1 on the rest or on everything; the time split per op, the surface metrics of
   `extract.py`, a picture of the border.
2. A second relief: nz-wanaka-21 front, same variants, so a rule holds on both kinds of ground.
3. If H1 holds: a design for the planner rule (tier 0 territory from reach and open area), with
   sentries that go red without it.
4. The extra-cut speed work (`planning/multitool_2026-11-26/extra_cut_air_0k/REPORT.md`) makes the R1
   cheaper wherever it runs; measure it with and without territories.

## Rules

- Constants derived or printed in a source in the repo. Every number in a results file comes from a script
  in this folder that asserts it.
- Heavy output under `~/.cache/rs_cam_wide/territory/`; disk had 92 GB free at the start: keep one run's
  G-code only when it is needed.
- The CLI is the frozen copy `/tmp/claude-1001/s/949112028092/scratchpad/rs_cam_cli_fix` (the working tree of
  2026-12-20 with the uncommitted core-entry fix), so the runs do not move when the tree is rebuilt.
