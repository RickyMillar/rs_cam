# Simulation perf campaign: status

Entry point of the work: `HANDOVER.md`. This file has one row for each step.
Evidence: `~/.cache/rs_cam_simperf/` (not in the repository).

## Operator rulings of 2026-12-10 (morning)

- Item A: commit. The operator accepts the route difference of the scrub
  stock and the scrub pause (`A_REPORT.md`).
- P2: commit. The operator accepts the moved report numbers (`P_REPORT.md`).
- T, R1, R2, R3, the 16 M cell ceiling, W3, W6 and W7 are approved, "as long
  as it is architected well".

## Steps

| Step | State | Commit | Time before, after | Memory before, after | Identity | Open points |
|---|---|---|---|---|---|---|
| Baseline repeat (6.2) | done 2026-12-09 | none | 2:34.6 and 2:32.6 wall; `simulate_s` 81.3 and 79.5; the machine was not quiet | 1.536 GB and 1.528 GB | `base_e2089b491` = `base_e2089b491_check`: IDENTICAL | take a quiet timing pair before K0 |
| Base nets at HEAD (6.1, G-OPGOLDEN, FM1) | done | none | | | 15 nets and FM1 green; G-OPGOLDEN red with its known rows; raw logs in `base_nets/` | |
| Quiet timing of HEAD (`head_quiet/`) | done | none | wall 1:45.9 and 1:46.0; `simulate_s` 55.7 and 56.9; `generate_s` 43.0 and 42.0; plan simulations 0.85, 11.4, 16.1 s | 1.525 GB and 1.531 GB | IDENTICAL, two runs | this pair is the "before" of K0 |
| K0 | done | `4401ef085` | wall 1:45.9 to 1:38.2; `simulate_s` 55.7 to 49.1 | 1.525 to 1.523 GB | IDENTICAL, two runs; nets green | 8 core `--lib` tests are red at HEAD too (list in `K0_REPORT.md`) |
| K2 | done | `545893944` | wall 1:38.2 to 1:36.8; `simulate_s` 49.1 to 47.7 | 1.523 GB, no change | IDENTICAL, two runs; nets green; G-OPGOLDEN and FM1 as at HEAD | `rs_cam_viz --lib` is not stable (one hang, one file race; see `K2_REPORT.md`) |
| K1 | done | `7f4ac7572` | wall 1:36.8 to 1:20.5; `simulate_s` 47.7 to 32.3 (HEAD: 55.7) | 1.523 GB, no change | IDENTICAL, two runs; nets green | a band with added material takes the old path; the level-slot condition can be more than is necessary |
| A | parked: evidence test and report only; `A.patch` comes last | `e2bf835cc` (test only) | | | the test pins each fixture | the operator question above |
| P0 | done | `c3d234c15` | no change (32.7 s) | no change | IDENTICAL | the memo miss is the model mesh identity, in both modulation modes [M] |
| P1 | done | `8ef80f7bb` | default: `simulate_s` 32.7 to 30.5 (1 hit of 4); modulation off: 31.5 to 15.0 (3 hits of 4) | default 1.52 GB no change; modulation off 1.51 to 1.61 GB | IDENTICAL in both modes | in the default mode a changed feed still makes a miss (item P2) |
| D | done (GUI path only) | `1cf48b9d7` | no change (the CLI never degrades) | estimate per cell at E = 9, G = 1: 874 B at stride 1, 727 B at stride 2, 690 B at stride 4 | IDENTICAL, two runs | the session door and the CLI have no preflight, so no degrade there; not seen on screen |
| W2.1 | done | `bfb6cbba8` | no change (`simulate_s` 31.4) | no change (1.519 GB; 29 B per cell) | IDENTICAL, two runs; G-OPGOLDEN and FM1 as at HEAD | 48 files; the storage is the same; the viz memory-budget worker tests can hang |
| W2.2 | done | `554fce95c` | no change (`simulate_s` 31.8) | peak RSS 1.519 GB to 1.34 GB; 29 B to 17 B per dexel cell | IDENTICAL, two runs; G-OPGOLDEN and FM1 as at HEAD | reference test: 204 000 steps against the old storage, 6 injections red |
| C, A16M, W3 (preflight door, no cell cap, one cell) | done | `4753548b8` | not measured (the operator uses the machine) | not measured; the wanaka test is open | IDENTICAL to `p2b/run_01`, two runs; G-OPGOLDEN and FM1 as at HEAD | a job over the old 16 M cap now takes the cell it asks for and can be refused by the preflight; not seen on screen |
| Core full gate (OR3) | NOT RUN: the disk stop fired | none | | | | The build of all core test binaries with the heavy features wrote 39 GiB in 3 minutes and took the disk from 49 GB to 9.5 GB free before a test ran. The lead stopped it and deleted only the files that this build wrote (49 GB free again). `cargo sweep --time 2` finds nothing to clean. The gate needs about 60 GB free, or a ruling to prune `target/debug/deps` (145 GB). The evidence in its place: for each item the 6.1 nets, G-OPGOLDEN and FM1 against HEAD, core `--lib` (the same 8 red), viz `--lib`, mcp, the full lint, and the benchmark identity. |
| A | done | `d4ded85ef` | `simulate_s` 30.5 to 21.5; wall 1:20 to 1:10.4 | peak RSS 1.34 GB to 1.21 GB; budget 634 to 502 B per cell (E = 9, G = 1) | IDENTICAL, four runs; G-OPGOLDEN and FM1 as at HEAD | a backward scrub maps one grid on the UI thread (0.3 to 0.5 s at 16 M cells) |
| P2 | done (operator ruling 2026-12-10), on top of A | `5dba09fff` | `simulate_s` 21.5 to 10.8 + 5.8 of carves; wall 1:10.4 to 1:08.6 | 1.21 GB | not identical to `base_e2089b491` by design: 3 header run comments, 16 summary values, the cut trace. Identical to the P2 runs before A. New baseline: `p2b/run_01` | a carve step's progress line says "simulating"; the carve uses the simulation preflight |

## Operator rulings (2026-12-09, evening)

- OR5 stays "no": P2 is a patch file if a report number moves.
- OR3 changes: one core full gate at the end of the run, with no other job.
- OR8 changes: one wanaka 0.1 mm run after item A, under
  `MemoryMax=12G`, `MemorySwapMax=0`, with no other job.
- W2.2 continues after W2.1. It is a patch file if a net is red.
- The other rulings of `HANDOVER.md` section 3 keep their defaults.

## Notes

- 2026-12-09: a second lead session took the work. The first session wrote
  `HANDOVER.md` and stopped before the first work item.

## State after the committed items (2026-12-10)

Benchmark job at `5dba09fff` (rivmap100 tiered finish, 0.1 mm), against the
quiet pair of HEAD at the start of the run:

| | Start | Now |
|---|---|---|
| Wall | 1:45.9 | 1:05.5 |
| `simulate_s` | 55.7 (4 simulations) | 10.4 (1 simulation) + `carve_s` 5.5 |
| `generate_s` | 43.0 | 43.5 |
| Peak RSS | 1.525 GB | 1.21 GB |
| Bytes for each dexel cell | 29 | 17 |
| Budget bytes for each cell (E = 9, G = 1, stride 1) | 874 | 502 |
| Cells that fit 12 GiB by the estimate (E = 9, G = 1) | 14.7 M | 25.7 M |

CPU profile (`~/.cache/rs_cam_simperf/final_perf/top.txt`, `perf record -F 199`):
swept stamp batch 19.3 %; `push_cutter_triangle_hull` 17.6 %;
`edge_drop_by_profile` (tapered ball) 13.6 %; `SpatialIndex::query_rect_into`
5.5 %; tapered ball `width_at_height` 5.4 %; `SpatialIndex::with_query` 5.2 %;
tapered ball `facet_drop` 4.8 %; tapered ball `drop_cutter` 4.7 %;
`swept_coverage` 4.5 %; `Polygon2::contains_point` 1.9 %. The table search
(`SegmentSurface::at`) is 1.0 %. Generation is now the larger part of the job.

## The wanaka 0.1 mm run (OR8)

Job `planning/rivmap_block_job/nz_wanaka_21_front_planner_review.toml`,
`--resolution 0.1 --memory-limit 12GiB`, in a 12 GB scope with no swap.

- After A (no P2): the budget guard stops the run at 4:56, "the job needs
  about 12.12 GiB". Peak RSS 12.3 GB.
- After A and P2: the kernel stops the process in its scope at 4:50, at
  12 GB, during the generation that follows the carve of `upto=45`. The plan
  carves take 0.07 to 18 s each. One panic of `cavalier_contours`
  (`pline.rs:139`, index out of bounds) is in the log before the stop.
- So the plan simulations are not what fills the memory of this job. The
  consumer is not known. Next step: the same run with an RSS sample every
  5 s and a larger scope, when the operator does not need the machine.
- The grid is clamped to 16 M cells (0.1066 mm) in both runs.

### The run with RSS samples (2026-12-10, HEAD `d7e39b8ff`, no cell cap)

Same job, `--resolution 0.1 --memory-limit 20GiB`, in a 24 GB scope, one RSS
sample every 5 s (`~/.cache/rs_cam_simperf/wanaka_c/rss.tsv`). The machine
load was high, so the times are not results.

- The run completes (exit 0). Peak RSS 18.3 GB (17.5 GiB). The preflight
  admits it at 20 GiB with the display mesh at every 2nd cell.
- Generation and the plan carves (0 to 420 s): RSS stays at or below 5.8 GB.
- The closing simulation starts at about 420 s. RSS goes from 3.4 GB to
  13.0 GB in 40 s, then to the peak. So the closing simulation is the
  consumer, and the two earlier 12 GB stops were its start.
- Inference, not a heap profile: the job has 22 entries, and each entry
  keeps one prior stock of 18.2 M cells, which its checkpoint shares (the
  term `E x dexel (prior stock)` of `budget/estimate.rs`). The early entries carve in
  under a second each, so many checkpoint grids appear in the first seconds.
- The CLI never scrubs, but it keeps every checkpoint stock (default O3).
  Proposal for a ruling: a surface that does not scrub keeps no checkpoint
  stock that a report does not read. Check with a heap profile first.
- The S5 memo refused the snapshot by size (`size_refusals=1`), as the R1
  stage 2 rule intends for a job of this size.
- The `cavalier_contours` panic (`pline.rs:139`) is in this run too; the
  offset cascade catches it and treats the ring as collapsed.

### Timing at HEAD (2026-12-10)

The benchmark job, `rivmap100_tiered_finish` at 0.1 mm. The core and CLI code
of `b6ae8150d` is the code of HEAD (the scrub change is viz only).

| Run | Time of day | wall | generate_s | simulate_s | carve_s | CPU | peak RSS |
|---|---|---|---|---|---|---|---|
| `p2b/run_01`, `run_02` (P2 baseline) | 07:00 | 1:08.7, 1:08.5 | 45.0, 44.7 | 10.78, 10.74 | 5.77, 5.83 | 710 % | 1.21 GB |
| `r1lite2/run_01`, `run_02` (HEAD core) | 12:56 | 1:08.9, 1:09.0 | 45.0, 45.0 | 10.73, 10.80 | 5.80, 5.84 | 708 % | 1.18 to 1.21 GB |
| `timing_head/run_01..03` (HEAD, loaded machine) | 14:36 | 1:18.0 to 1:18.5 | 51.1 to 51.8 | 11.7 to 12.0 | 6.5 to 6.9 | 665 % | 1.18 to 1.22 GB |

- The preflight door, the cap removal, W3, T step 1 and R1-lite do not
  change the time or the peak memory of this CLI job. That is the intent:
  none of them touches the stamp path, and the CLI stores no snapshot.
- The loaded runs are slower in every phase by the same share, generation
  included. Read a run only when its CPU share is near 710 %.
- Every run: output `IDENTICAL` to `p2b/run_01`.

### The T band test and the quick jobs (2026-12-10)

Three rounds in turn (8, 4, 2 rows; `~/.cache/rs_cam_simperf/band_test.txt`),
the benchmark job, a loaded machine. The order in turn gives each variant
the same load.

| `BAND_ROWS` | `simulate_s` (3 runs) | mean | `carve_s` mean | peak RSS |
|---|---|---|---|---|
| 8 (HEAD) | 11.20, 11.78, 11.05 | 11.34 | 6.16 | 1.21 GB |
| 4 | 10.93, 10.18, 10.06 | 10.39 (-8.4 %) | 5.47 (-11 %) | 1.25 GB (+2.6 %) |
| 2 | 10.39, 10.64, 10.43 | 10.49 | 5.50 | 1.32 GB (+9 %) |

- 4 rows passes the keep bar of 3 %. 2 rows gains no more and costs memory.
- G-code, `summary.json` and each `tp_*.json`: identical for 8, 4 and 2.
  Only `simulation.json` (the cut trace) differs, as `T_R3_DESIGN.md` 2.5
  predicts for the volume sums.
- The value change to 4 is in work (`T_REPORT.md` when done).

The two quick jobs, one run each at HEAD, the same loaded machine:

| Job | wall | `generate_s` | `simulate_s` | `carve_s` | peak RSS |
|---|---|---|---|---|---|
| `rivmap100_single_step` | 1:23 | 40.4 | 22.2 | 9.0 | 1.66 GB |
| `rivmap100_memory_small` | 0:51 | 22.9 | 18.6 | 0.03 | 1.42 GB |

- `rivmap100_memory_small` is the better job for a simulation flame graph:
  51 s, and the closing simulation is 36 % of the wall.
- `rivmap100_single_step` is slower than the benchmark of record; it is not
  a quick job.

## Open decisions and open points

1. R3 (closed-form surface rule): the lead recommends "do not do it". The
   search is 1.0 % of the CPU after K1. The stock change is up to 39 µm for
   a V-bit, not below a micron (`T_R3_DESIGN.md`).
2. T (more bands): only the small variant, and only where it saves 3 % or
   more (`T_R3_DESIGN.md`). Estimate: 0.5 to 1.5 s of 10.4 s.
3. R1: the full split gains nothing after P2 (the memo cannot hit). The
   design proposes R1-lite for the GUI edit loop (`R1_R2_DESIGN.md`).
4. R2: frees no memory after item A as the review states it. Deferred
   behind the session-door preflight (`R1_R2_DESIGN.md`).
5. The ceiling, W3 and the preflight door: done (`CEILING_REPORT.md`).
6. W6 and W7: the design recommends no design phase for either.
7. The surface table understates a V-bit near its tip axis by 43 to 61 µm,
   on every route, today (`T_R3_DESIGN.md`). It needs its own ruling.
8. The two stamp routes differ on a sloped move (up to 0.011 mm). After A
   only the viewer's forward replay still uses the playback route.
9. A backward scrub maps one grid on the UI thread (0.3 to 0.5 s at 16 M
   cells). Follow-up: move the map to a worker.
10. The core full gate did not run (disk). It needs about 60 GB free.
11. `rs_cam_viz --lib`: `with_no_settings_the_budget_is_half_of_the_system_memory`
    can hang; `import_model_with_options_matches_the_dialog_p4_8` can fail in
    a parallel run.
12. 8 `rs_cam_core --lib` tests are red at the start of the run and now
    (`~/.cache/rs_cam_simperf/base_nets/core_lib_red_at_head.txt`).
13. K1: a band with added material takes the old path; the level-slot
    condition can be stricter than is necessary.
14. Items D and P2 (GUI plan carve) are not seen on screen.
15. Generation is 43.5 s of the 65 s wall; about half of the job CPU is
    push-cutter and drop-cutter work for the tapered ball. Not in the scope
    of this campaign.

## Hand-over (written 2026-12-10 15:15; read this first)

Committed and gated today, none pushed: the preflight door and the cap
removal (`4753548b8`), the folder file trim (`ef432d098`), T step 1
(`fee5b4006`), R1-lite (`b6ae8150d`), the scrub map off the UI thread
(`d7e39b8ff`). The sections above hold the timing at HEAD, the wanaka run
with RSS samples, the T band test and the quick-job timing.

Item T is done: `6a1d28b43` (`BAND_ROWS` 4, `T_REPORT.md`). Quiet machine, two
runs: wall 1:07.7, `simulate_s` 10.0 (-6.8 %), `carve_s` 5.2 (-10.5 %), peak
RSS 1.27 GB (+4 %). The identity baseline is now
`~/.cache/rs_cam_simperf/band/full4b`. The sort of `semantic_summaries`
compares the MRR at 6 significant digits; that moved 57 positions of the
list once (first at 352, below the MCP cap of 200).

The disk: the lead deleted old test executables of `target/debug/deps`
twice on the operator's word. The core full gate runs after that as the
last job (`~/.cache/rs_cam_simperf/full_gate/gate.log`, `summary.txt`).

Operator rulings, 2026-12-10 evening ("all your recommendations"):

- Wanaka memory: go. A heap profile (or an equal instrument), then a design
  for "a surface that does not scrub keeps only the stocks a report reads".
  This replaces R2.
- Generation speed: one profile and a findings list, no code; the operator
  then chooses.
- The V-bit table defect (43 to 61 um near the tip axis): fix it. It moves
  stock bits and goldens of V-bit jobs; the ruling accepts that.
- R3: dropped. W6 and W7: closed, no work.
- The full-gate failures: the lead fixes what the campaign caused and lists
  the older ones (`FULL_GATE_TRIAGE.md`).
- A push is the operator's call, after the full gate is clean or explained.

Open, in order:

1. The core full gate has not run. The disk has 32 GB free; the gate writes
   about 40 GB (`target/` holds 129 GB). It needs the operator to free disk
   space, then `RS_CAM_GUARD=off` and `~/.cache/rs_cam_simperf/full_gate.sh`.
2. The wanaka memory: confirm with a heap profile that the `E x prior
   stock` term fills the closing simulation, then ask the operator for a
   ruling on "a surface that does not scrub keeps no stock that no report
   reads" (see the wanaka section).
3. R1-lite is not measured in the GUI: the gain after an edit, and whether
   the rivmap100 snapshot at 0.1 mm fits under the 1.5 GB memo cap. Needs a
   GUI built from HEAD (`gui_status`, then `gui_restart`).
4. The scrub change is not seen on screen (a backward scrub in a rotated
   setup).
5. The token saving of the agent types is not measured
   (`planning/token_efficiency_tools/`).
6. Not without an operator word: R3, R2, W6, W7, the V-bit table defect,
   generation speed. Generation is 45 s of the 69 s benchmark.

The list below is the older one; its steps 1 to 4 are done.

## Next steps for the next session (written 2026-12-10, at `4753548b8`)

The tree is clean under `crates/`. Nothing is pushed. Launch
`rs-cam-implementer` and `rs-cam-designer` (`.claude/agents/`), one stage
for each agent; the Bash guard hook holds the machine rules.

Operator rule of 2026-12-10: take NO timing, profile or memory-peak result
until the operator says that the machine is free. Run the benchmark job only
as an identity check (`~/.cache/rs_cam_simperf/bench.sh`, baseline
`BASE=~/.cache/rs_cam_simperf/p2b/run_01`).

In order:

Done since this list was written: step 1 (`ef432d098`; history in
`planning/folder_notes/`) and step 2 (`fee5b4006`; job output identical, nets as at
HEAD). Step 3 (R1-lite) is done: `b6ae8150d`, `R1_LITE_REPORT.md`; bits equal; the gain
and the snapshot size against the 1.5 GB memo cap are not measured. Step 4
(scrub map off the UI thread) is done: `d7e39b8ff`, `SCRUB_OFF_UI_REPORT.md`; not
seen on screen. Next: step 5.

1. Trim the folder `CLAUDE.md` files over 4,000 characters (token review F6;
   13 files; `feeds/CLAUDE.md` is the largest). Move dated history to
   `planning/`; keep invariants, sentries and traps.
2. T, step 1 only: remove the free `band_rows` argument of
   `begin_toolpath` (`T_R3_DESIGN.md`); no bit changes. The 4-row and 2-row
   test waits for the timing pass (keep bar: 3 % of `simulate_s`).
3. R1-lite: the GUI keeps the simulation snapshot between runs and resumes
   at the first entry that differs (`R1_R2_DESIGN.md`).
4. Move the scrub map (`SimCheckpointMesh::scrub_stock`) off the UI thread.
5. When the machine is free: the timing pass (benchmark pair, a profile),
   the wanaka 0.1 mm memory test with an RSS sample every 5 s in a larger
   scope (the cap is gone, so the grid is 18.2 M cells now), the quick-job
   timing of `rivmap100_single_step` and `rivmap100_memory_small`, and the
   core full gate (needs `RS_CAM_GUARD=off` and about 60 GB of disk).
6. Measure one work item with `planning/token_efficiency_tools/` to see
   what the agent types and the trimmed start save.

Not to do without a new operator word: R3, R2, W6, W7, the V-bit table
defect (open decisions 1, 4, 6, 7 above), generation speed.

## The core full gate at 4 rows (2026-12-10, 17:50 to 19:09)

The lead ran the core full gate on the committed tree `927153ddf`.
The log is `~/.cache/rs_cam_simperf/full_gate/gate.log`.

- 6033 tests passed, 77 failed, 345 ignored, in 39 targets.
- The 39 targets are the same 39 as in the run `recovery8` on the 8-row tree.
- One more test failed: `feeds::envelope::tests::the_envelope_meets_its_time_budget`.
  It is a time test and it is in the list of 8 known red lib tests.
- Thus item T adds no failure to the full gate.

`FULL_GATE_TRIAGE.md` gives the cause of each failure: 2 from this campaign,
51 older, 23 not decided.

- The 2 of this campaign are the scans `setters_are_crate_private_wp15b` and
  `setters_have_rows_wp15a`. They did not know `carve_plan_stock` (P2).
  The door is now in `COMPUTE_DOORS` of the two scans; the two scans are green (2 + 2).
  The lead net set (`nets.sh`) now holds the two scans.
- The 23 need a baseline batch on the code of `e2089b491`. Not yet done.

Next: `RETENTION_DESIGN.md` edit 0 (one log line for each group) and edit 1
(clear the plan stock cache before the closing simulation), then one wanaka run.

## Wanaka 0.1 mm with the memory log (2026-12-10, HEAD `05d391263`)

Run: `~/.cache/rs_cam_simperf/wanaka_d` (`wanaka_rss.sh`, 24 GB scope, limit 20GiB).
Exit 0. Wall 7:06 on a quiet machine. Peak RSS 17.23 GB (16.05 GiB); before edit 1 it was 18.3 GB.
`plan_cache.clear()` freed 0.54 GiB of RSS (6.23 to 5.65 GB).

The owners at each log line, in GiB (`mem.txt` in the run folder):

| Line | Grids | Grid bytes | of which overflow | `column_deviations` | Cut samples | Mesh | RSS |
|---|---|---|---|---|---|---|---|
| before first group | 0 | 0 | 0 | 0 | 0 | 0 | 2.03 |
| after group 0 | 16 | 4.61 | 0.00 | 1.31 | 0.40 | 0.41 | 7.99 |
| after group 1 | 18 | 5.18 | 0.00 | 2.62 | 0.40 | 0.41 | 9.27 |
| after group 2 | 18 | 5.18 | 0.00 | 2.62 | 0.40 | 0.41 | 10.20 |
| after group 3 | 26 | 9.28 | 1.80 | 5.25 | 1.61 | 0.39 | 15.74 |
| after run | 25 | 8.71 | 1.51 | 5.25 | 1.61 | 0.39 | 15.50 |

Findings:

- `column_deviations` is the owner that the account did not have: 5.25 GiB, one third of the peak.
  The memory estimate does not book it. The GUI drops it when it adopts a run.
  A search finds no production reader of the field in the CLI project walk (to verify before an edit).
- The cut samples hold 1.61 GiB at a fill of 62 %: 0.6 GiB is unused capacity.
- The overflow pools of group 3 hold 1.5 to 1.8 GiB.
- The log now explains the RSS (the sum of the owners is near the RSS at each line).
- The retention rule of `RETENTION_DESIGN.md` (edits 2 to 7) frees 2.0 to 2.6 GiB. `column_deviations` is the larger and simpler gain.

## Generation profile of the benchmark (2026-12-10, no code change)

Run: `~/.cache/rs_cam_simperf/gen_prof` (`perf record -F 199`, `rivmap100_tiered_finish`, 0.1 mm, HEAD `05d391263`).
`generate_s` 44.6, `simulate_s` 10.0, `carve_s` 5.0. The call chains did not resolve, so the
attribution uses the log times and the symbols of each time window (`perf report --time`).

| Step (log times) | Wall | Top symbols of the window |
|---|---|---|
| 3D rough (adaptive3d, flat tool) | 7.0 s | `SpatialIndex::query_rect_into` 20 %, `point_drop_cutter` query 16 %, `Polygon2::contains_point` 14 %, flat `edge_drop` 10 %, `max_conservative_top_z_in_disc` 9 % |
| Finish tier 0 (R2.0 tapered ball) | 3.2 s | not read |
| Finish tier 1 (R1.0): decompose and field | 3.8 s | tapered ball drop cutter |
| Finish tier 1: scallop rings and toolpath | 7.5 s | `edge_drop_by_profile` (tapered ball) 42 to 45 %, `drop_cutter` 15 to 17 %, `facet_drop` 14 to 15 %, `contains_point` 9 % |
| Finish tier 1: from "Scallop toolpath complete" to the link line | 19.7 s | `push_cutter_triangle_hull` 55 %, tapered ball `width_at_height` 16 %, `Fiber::add_interval` 4 % |

Whole run, self time: swept stamp batch 22 %, `push_cutter_triangle_hull` 17 %, tapered ball `edge_drop_by_profile` 13 %,
the mesh index 10.6 % (two symbols), tapered ball `width_at_height` 5 %, `drop_cutter` 4.6 %, `facet_drop` 4.5 %.

Findings (candidates for the operator; no edit is made):

1. The push cutter phase of finish tier 1 is 19.7 s, 44 % of the generation. One function holds 55 % of it.
   It is the waterline part of `unified_finish` for the steep regions (51 very steep islands). The largest candidate.
2. `width_at_height` of the tapered ball is 16 % of that phase (3 s). The push cutter calls it for each triangle; a table or a value held for each fiber level is a candidate.
3. The drop cutter of the tapered ball (`edge_drop_by_profile`) is about 60 to 75 % of the scallop steps (about 11 s). It is a profile search for each edge; a closed form or a tighter triangle filter is a candidate.
4. The rough step spends 36 % in the mesh index and 14 % in `Polygon2::contains_point`. Smaller: 7 s in total.
5. Each candidate can move toolpath bits (G-OPGOLDEN); a change needs a design first.

## The run stores no column deviations (2026-12-11)

`COLUMN_DEV_DESIGN.md`, `COLUMN_DEV_REPORT.md`. The stored `SimulationResult::column_deviations` and
`PrefixState::column_deviations` are deleted. `collect_checkpoint_column_deviations` is the one door.
A group with no entries gives no columns (no reader).

- Proof: `column_deviation_is_the_same_and_fast_perf4` keeps every pin and reads the door: 2 passed.
- Gates: clippy clean; core `--lib` 2956 passed, the same 8 red; viz `--lib` 726; cli; mcp 40; sentries
  devmodel 3, cdev 2 (new), r1 6, s5 21, b1_b2_b3 13, preflight_c 5, p2 12, f140 4; five injections red.
- Lead: benchmark `IDENTICAL` to `band/full4b`; RSS 1.165 GB (before 1.219 GB).
- Wanaka 0.1 mm (`wanaka_e`): exit 0, peak RSS 13,756,244 KiB = 13.12 GiB. Before: 17,231,620 KiB = 16.43 GiB.
  The peak is 3.3 GiB (20 %) lower. Correction: `/usr/bin/time` prints KiB; the older sections of this file
  that give "17.2 GB" and "18.3 GB" are 16.43 GiB and 17.47 GiB.
- The real memory of the field was 2.73 GiB (the length), not 5.25 GiB (the capacity).

The operator tried the GUI on wanaka at 0.2 mm (build of `a56704889`): scrub and run are usable.

## The simulation reads a V-bit cone exactly (2026-12-11)

`VBIT_TABLE_DESIGN.md`, `VBIT_REPORT.md`. `MillingCutter::radial_form()` (no default) gives the form of each
shape; only the V-bit gives `Cone`. `RadialProfileLUT` reads a cone as `sqrt(q)/t`; K1 uses `DropModel`.

- Moved, V-bit only: the six vbit60 pins of `the_six_cell_loops`. Ties: the six loops agree; no flat or ball
  pin moved; the new sentry `a_vbit_cut_meets_the_exact_cone_g_vbitcone` is green (3) with six red injections;
  the new stock is nowhere deeper than the old table gave and rises by at most 1.62e-5 mm on that fixture
  (bound 2.03e-2 mm).
- Gates: core `--lib` 2958 passed, the same 8 red; viz `--lib` 726; mcp 40; cli; clippy clean.
- Lead: benchmark `IDENTICAL` twice (its V-bit toolpath is disabled); `simulate_s` 9.91 / 9.93, `carve_s` 4.83 / 5.06,
  RSS 1.166 / 1.159 GB.
- Not done: a flat-tip V-bit (`tip_diameter`) is still a sharp cone in the simulation. Separate defect.
- The simulated V-bit output of wanaka, nz_south and ux_2d_star changes (not run again).

`UNREAD_FIELDS_SWEEP.md`: no second owner of the size of `column_deviations`. Largest: the display mesh on the
CLI path (424 MB on wanaka), then copies in the cut sample (60 MB each).

## The push cutter window stopped at step 3 (2026-12-11)

`GEN_PUSHCUTTER_DESIGN.md`, `GEN_PUSHCUTTER_REPORT.md`. Nothing of this item is in the tree.
The work is the patch `~/.cache/rs_cam_simperf/pcw/step3_full.patch`.

- Step 0: a VerySteep region uses 2.6 to 4.2 % of the fibers that it pushes; about 96 % of the push work is waste.
- Step 2 (the sort): moved nothing.
- Step 3 (the window): the G-code is not byte-equal. A loop that crosses the region edge can run in the
  opposite direction, and the minimum-segment floor then gives a different point count.
- Cause: `chain_segments` gives a loop the direction of its first segment in row-major order, from the
  `MS_CASES` edge-pair order. The direction does not depend on the material side. No later stage sets the
  cut direction of a waterline ring (report section 10).
- One loaded run of the wrong-output window: `generate_s` 38.5 against 45.5.

Open for the operator: a direction rule for waterline rings (it moves the goldens of every waterline op).

## The 23 undecided full-gate failures are older (2026-12-11)

Batch: `~/.cache/rs_cam_simperf/base23` (`run.sh`, `summary.txt`, one log for each target). The 15 targets ran
on the code of `e2089b491` (the commit before the campaign) with the gate features, in a worktree with its own
target folder (2.6 GB; both are deleted).

- All 15 targets are red at `e2089b491`, with the same 23 test names.
- 22 of the 23 panic messages are in the 4-row full-gate log, character for character.
- The other one (`a_geodesic_arc_end_reads_the_stock`) differs only past the 13th digit of two ratios
  (1.331434945323434 against 1.331434945323422). That is the sum order of item T; the failure is the same.
- Verdict: the 23 are older. With `FULL_GATE_TRIAGE.md`: the campaign caused 2 full-gate failures, and both
  are fixed (`f95e69345`). 75 failures remain (the 4-row run had 77), all older than the campaign, in 37 targets.

The core full gate is thus not clean, but each failure is explained.

## Waterline rings have a direction rule: steps S1 and S2 (2026-12-11)

`WATERLINE_DIRECTION_DESIGN.md`, `WATERLINE_DIRECTION_REPORT.md`. Operator rulings: the default is climb;
`unified_finish` gets its own `waterline_climb` field (step S4, not yet done).

- The marching-squares table gives each segment a travel direction with the material on its right (climb with M3).
  The chainer joins segments by the shared lattice edge.
- Benchmark: all 89 levels keep the same undirected segment set. All 943 boss rings are bit-identical;
  all 1345 hole rings are reversed. No golden of the repository moves (their fixtures hold only boss rings).
- `Finish tier 1 [R1.0]`: the ring length is equal (31675.479 against 31675.470 mm; the largest path deviation
  is 0.026 mm, bound 0.030 mm from the arc fit). The links are 180.09 mm (3.9 %) longer with the same link and
  retract counts: a reversed open arc swaps its entry and its exit, and the linker never reverses a fragment.
  The removed volume moves by -0.025418 mm3 of 1070.07 (lead ruling: the toolpath moved, not the simulation).
- The first proof item P6 (cutting length within 1e-3) failed at 4.8e-3. The lead did not widen it: P6a (rings),
  P6b (links) and P6c (the label order) replaced it, and each passed.
- Gates: core `--lib` 2963 passed, the same 8 red; opgolden the same 36 lines; viz `--lib` 726; mcp 40; cli; clippy clean.
- New benchmark reference: `~/.cache/rs_cam_simperf/band/wldir` (two lead runs `IDENTICAL` to it).
  `band/full4b` stays the reference of the commits before this one.
- `compare_runs.py`: a `None` key no longer stops the sort.

Next: S4 (the parameter), S5 (the sort), S6 (the window; byte-equal to S5).

## The `climb` field and the push cutter window: steps S4 to S6 (2026-12-11)

`WATERLINE_S4_S6_REPORT.md`.

- S4: `climb` on the waterline operation and `waterline_climb` on `unified_finish`, default `true`.
  `false` reverses each ring and keeps its start. The benchmark G-code is byte-equal; `simulation.json` differs
  only in `operation_config_hashes/8` and `/9` (the new key is in the config).
- S5 (the sort): nothing moves.
- S6 (the window): a VerySteep region pushes only the fibers near it, on the global lattice.
  `WINDOW_PAD` is 2, with its proof at the constant; a case with a wall on a lattice line shows pad 1 red.
  Seven injections: six red; the seventh (the clip at the bare envelope radius) has no case at f64 resolution,
  and the derivation at `FiberWindow::of` is its proof. The windowed levels push 6407 fibers, before 37840.
- Gates: core `--lib` 2966 passed, 7 red (all of the known 8; the time test passed); viz `--lib` 726; mcp 40;
  cli; f140; clippy clean.
- Lead: new reference `~/.cache/rs_cam_simperf/band/wlwin` (its `job.nc` is byte-equal to `band/wldir`).
  Two runs `IDENTICAL`: `generate_s` 38.80 / 38.41 (before 45.03 / 45.71: -6.8 s, -15 %), wall 1:01.2 / 1:00.8
  (before 1:07.0 / 1:08.0), `simulate_s` 9.94 / 9.92, `carve_s` 5.11 / 5.08, RSS 1.13 / 1.16 GB. Load 2.6 to 3.6.

Benchmark over the campaign: wall 1:45.9 to 1:01, simulation work 55.7 s to 15.0 s, generation 45.1 s to 38.6 s.
Open: the serial route stage of that phase (6.5 s, own design); the display mesh on the CLI path (424 MB on wanaka).

## The route and link stage of the unified finish (2026-12-11)

`GEN_ROUTE_STAGE_DESIGN.md`, `GEN_ROUTE_STAGE_REPORT.md`. Every step leaves the benchmark `IDENTICAL` to
`band/wlwin` and `job.nc` byte-equal.

- Step 1: `route_greedy` skips a candidate that an exact lower bound shows cannot win; minimum by (cost, j).
- Step 2: `maximal_inside_intervals` reads an edge grid (`geometry/edge_grid.rs`, `ClipEdges`). Saving 0.94 s.
- Step 3: the relinks of the regions run in parallel after the serial cuts (`finish_regions`), results by region index.
  The calling thread checks the cancel flag between batches; the worst gap is one relink, as before (4.4 s on region 8;
  `surface_link.rs` holds no cancel check, before or now).
- Not proved: the build with no default features. HEAD does not compile that way either (`use rayon` in 7 files).
- The order injection by `par_bridge` is red only on some runs (a race); the fixed reverse order injection is red always.
- Lead gates: core `--lib` 2972 passed, the same 8 red; viz `--lib` 726; mcp 40; cli; f140; clippy clean.
- Lead runs: `generate_s` 31.30 / 31.34 (before 38.80 / 38.41: -7.3 s, -19 %), wall 0:53.9 / 0:54.0,
  `simulate_s` 10.04 / 10.07, `carve_s` 5.11 / 5.08, RSS 1.19 / 1.17 GB. Load 3.9 and 7.4.

Benchmark over the campaign: wall 1:45.9 to 0:54, generation 45.1 s to 31.3 s, simulation work 55.7 s to 15.1 s.
Open in that phase: the air-cut filter (1.25 s); 81 of 91 tier 1 routes take the boundary path (cause not read).
Operator rulings 2026-12-11: the CLI shows its own (lower) preflight number; the programmed Z of a V-bit is the flat tip face.

## The flat-tip V-bit (2026-12-11)

`VBIT_FLAT_TIP_DESIGN.md`, `VBIT_FLAT_TIP_REPORT.md`. Operator rulings: the programmed Z is the flat tip face; one
implementation.

- `VBitEndmill` owns the tip (constructor argument, private field). The functions of `tool/vbit.rs` are the only
  V-bit shape formulas; scan sentry `one_vbit_shape_owner_g_vflattip` (limits: core only; a formula split over two lines).
- The stock table (`RadialForm::Cone { tan_half_angle, tip_radius }`), the drop and push cutter, V-carve, chamfer,
  inlay, edge clear, the feeds and the GUI tool drawing read that shape. Sentry `a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip`.
- A tip of 0 does not move: benchmark `IDENTICAL`, `job.nc` byte-equal, opgolden the same 36 lines.
- Moved, each with a derivation: the b3 hint for a V-bit with a tip, `g_vdepth` for the 20 degree V with a 0.3 mm tip.
- By ruling, not yet run: the `project_curve` output of `nz_south.toml` and `nz_wanaka_21.toml` moves (walls 0.8507 mm, computed).
- Lead gates: core `--lib` 2972 passed, the same 8 red; viz 726; mcp 40; cli; f140; clippy clean.
- Open: no finding type for an outline narrower than the tip (V-carve, chamfer, inlay pocket, edge clear give a
  `tracing::warn!` only); V7 (the `found` error of `facet_drop`, moves sharp bits); an unknown tip stops generation,
  and the simulation reads it as 0.

Lead error found here: the gate of 8d037258a (waterline climb) did not run `ramp_reach_clamp_pr8b`; the ramp finish
reads the waterline rings and its pin moved 4.914 to 4.977 mm. Proved by a run on 39ed90291 and 8d037258a; re-pinned.
A run of 754 of the core test targets shows no other red target that the full gate of 927153ddf does not hold.

## The display mesh on request, stage 1 (2026-12-11)

`MESH_ON_REQUEST_DESIGN.md`, `MESH_ON_REQUEST_REPORT.md`. Operator ruling: the CLI shows its own, lower preflight number.

- `SimulationRequest.reads: SimReads` (`Viewer { deviation_model }` | `Batch`), required; `model_mesh` is gone.
  `SimulationResult.display: Option<SimDisplay>`. Only the GUI lane passes `Viewer`. A batch reader that needs a mesh
  builds it from a kept stock (`build_mesh`). Sentry `a_batch_run_builds_no_display_mesh_mor`, 7 injections red.
- The preflight books the display terms only for `Viewer` (`SimReadsKind::builds_display`).
- Lead gates: core `--lib` 2972 passed, the same 8 red; viz 726; mcp 40; cli; f140; all core test targets compile; clippy clean.
- Benchmark: `IDENTICAL`, `job.nc` byte-equal; RSS 955,868 KiB (before 1,193,080 / 1,174,800: -19 %); `generate_s` 30.99.
- Wanaka 0.1 mm (`wanaka_f`): peak 12,358,232 KiB = 11.79 GiB (before 13.12 GiB), wall 7:08 (before 9:15; that run was
  before the generation work). The caught `cavalier_contours` panic of toolpath 22 is in the run before too.
- Not proved by a test: the `screenshot_simulation` PNG path (it needs a GPU). Stage 2 (the kept grids) is not started.

## The kept grids, stage 2 of the mesh on request (2026-12-11)

`KEPT_GRIDS_REPORT.md`. Under `SimReads::Batch` a run keeps only the stock grids that an entry reads; a `Viewer` keeps all.

- Owner: `SimReadsKind::kept_grids` (`compute/stock_retention.rs`); the run and the preflight both call it.
- Wanaka 0.1 mm (`wanaka_g`): peak 9,822,284 KiB = 9.37 GiB (before 11.79 GiB; at the start of 2026-12-10 17.47 GiB);
  `summary.json` equal to the run before; 18 grids kept, before 25.
- Benchmark: `IDENTICAL`, `job.nc` byte-equal, RSS 947,536 KiB (one group: no saving expected).
- Lead gates: core `--lib` 2974 passed, the same 8 red; viz 735; mcp 41; cli; f140; all core test targets compile; clippy clean
  (the tree held the `ui_input` edits of the UI review session; they are not in this commit).
- Break: after a batch run, an op changed from Fresh to FromRemainingStock holds no prior stock until the next
  simulation; `snapshot_is_current` refuses a stale one. The GUI is not affected.
- Timing not valid in this gate: the machine was loaded (load 8 to 9, a GUI job of the other session).

## Open defect found by the UI review session (2026-12-11), not from this campaign

A default box obstacle (min 0,0,0; max 30,15,20; clearance 3) on a dome job (50 x 50 x 20 stock, Model silhouette
boundary, Center containment, offset 6 mm, 6 mm tools) makes 3D Adaptive and Scallop Finish refuse: "no area of the
boundary is left" (`session/compute/generation.rs`, `boundary_collapse_of`). The sentence does not name the obstacle.
The job without the obstacle generates. Reproduced through the CLI on HEAD, on 4c9c8413d and on e2089b491
(2026-12-09, before the campaign): it is older behaviour. Files: `~/.cache/rs_cam_simperf/obst/`. Cause not read.

## Finish path work (machine time), 2026-12-11 night

`FINISH_PATH_FINDINGS.md`. Operator ruling: a finish toolpath may move if no new flag appears and it gets more efficient.

- Territory switch: the benchmark with `territory_clip = true` gives a byte-equal `job.nc` (`terr/tclip`). The clip
  acts only inside a crease claim with `CreaseReference::MachinedStock` and a `territory_stock`; the fixture has
  neither, and no warning prints. Candidate 1 of the findings is a design question, not a dial.
- Landing split (`LANDING_SPLIT_REPORT.md`): STOPPED, not committed. The split is correct (922 legs, only split
  vertices, no new flag) but saves 0 s: `dressup/feed_modulation.rs` (Phase 3 plunge guard) and `dressup/feedopt.rs`
  (G-FEEDOPTPLUNGE) set every steep move to the plunge feed by its shape, not its intent. A saving needs an exception
  in a safety guard: OPERATOR RULING NEEDED. Patch kept: `~/.cache/rs_cam_simperf/land/landing_split.patch`.
- Short fragments (`SHORT_FRAGMENTS_FINDINGS.md`): the short runs are real cuts (0.025 to 0.035 mm3 per mm, long runs
  0.0345); a length rule leaves ridges. Links are not refused (1331 of 1348 junctions link). The cost is the landings:
  818 `entry_plunge` moves take 161.8 s. No safe air-run drop exists today. The tier map (`tier_islands`) owns the
  tier 1 territory; the clip is the wrong tool. Small design in the file: `InertClaimsDialFinding` reports a dead
  `territory_clip` (not built yet).
- The benchmark fixture is older than the planner defaults (G-PLANDEFAULTS, f15c18842): `treatment` is
  `slope_compensated`, the default is `Formed`; no `fill_holes_below_mm2`, the default is 6400. Lead runs
  (`terr/vformed`, `terr/vfill`; the variant files are in `terr/variants/`, not in the repo):
  `formed`: tier 1 2345.9 s to 1920.0 s (-18 %), job 5979 s to 5553 s, 0 collisions, 0 findings; ONE NEW WARNING:
  `project.sim_outside_envelope` on tier 1 (3 of 28086 cutting samples). `formed` + fill 6400: 1920.2 s, the same
  warning (2 samples). The simulated surface is not compared yet. Not adopted: the new warning and the fixture
  change need the operator.

## The exact skip in the tapered-ball drop cutter (2026-12-12)

`GEN_DROPCUTTER_DESIGN.md`, `GEN_DROPCUTTER_REPORT.md`. The implementer stopped on two gaps of the design proof before
any edit; the lead ruled: the HEAD visit order stays (a seed-first order can change the sign of a zero `cl.z`; the
seed drops onto a scratch point and gives only a skip threshold), and no typed radial slack (the margin is
`mesh::point_acceptance` per triangle; a sliver, a degenerate face and a non-finite value are always evaluated).

- `drop_over_candidates` (`surface/dropcutter.rs`) is the one drop loop (`point_drop_cutter`, four tier map sites).
  `MillingCutter::profile_floor` is required; only `TaperedBallEndmill` gives a floor. Proof at `can_raise` (`tool/mod.rs`).
- Sentry `the_drop_floor_changes_no_bit_g_dropfloor` (`to_bits` against the loop with no skip; the zero cases), 5 injections red.
- Evaluated per query: 24.8 of 405.8 candidates (tier 1 tool), 63.1 of 301.9 (tier 0 tool).
- Lead gates: core `--lib` 2975 passed, the same 8 red; viz 735; mcp 41; cli; f140; clippy clean.
- Lead runs: `IDENTICAL` twice, `job.nc` byte-equal; `generate_s` 25.26 / 24.80 (before 30.99: -6 s, -20 %), wall 0:48.8 /
  0:48.4, RSS 0.95 GB (load 4.0 and 3.3). Wanaka 0.1 mm (`wanaka_h`): `summary.json` equal to `wanaka_g`, peak
  9,801,636 KiB, wall 7:19 (before 7:23: no gain there; where the wanaka time goes is not profiled).

Benchmark over the campaign: wall 1:45.9 to 0:48.4; generation 45.1 s to 24.8 s; simulation work 55.7 s to 15.7 s; RSS 1.53 to 0.95 GB.

## The slab index of the point-in-polygon test (2026-12-12)

`GEN_DROPCUTTER2_DESIGN.md` stage 1, `GEN_SLAB_REPORT.md`. A fresh profile (`prof2`) showed that the serial cost was the
ray cast `point_in_polygon` (2.9 s on one thread), not the drop cutter (its samples run on many threads).

- `RingSlabs`, `PolygonSlabs`, `IndexedPolygon` in `polygon.rs`: one y-slab edge index per ring, one shared `crosses`
  helper, one `slab_of` rule. Users: `RegionSet::contains` (lazy `OnceLock`) and three grid loops of `adaptive3d/path.rs`.
- Sentry `--lib g_raycastslab` (differential against the ray cast); injections red (2b in place of 2: the design's
  injection 2 cannot go red, the build and the query share `slab_of`).
- Lead gates: core `--lib` 2978 passed, the same 8 red; viz 735; mcp 41; cli; f140; clippy clean.
- Lead runs: `IDENTICAL` twice, `job.nc` byte-equal; `generate_s` 21.56 / 21.62 (before 25.26 / 24.80: -3.4 s, -14 %),
  wall 0:45.2 (load 2.9 and 7.1). Wanaka 0.1 mm (`wanaka_i`): `summary.json` equal, wall 7:10 (before 7:19), peak 9.34 GiB.

Benchmark over the campaign: wall 1:45.9 to 0:45.2; generation 45.1 s to 21.6 s; simulation work 55.7 s to 15.6 s; RSS 1.53 to 0.95 GB.
Not started: stage 2 (a floor for the flat end mill, about 0.9 s) and a skip per index cell; both wait for a profile with call chains.

## A floor for the flat end mill and a top z per index cell (2026-12-12)

`GEN_DROPCUTTER3_DESIGN.md`, `GEN_DROPCUTTER3_REPORT.md`. A profile of wanaka (`wanaka_prof`, HEAD fb1fd743b) showed about
32 % of the samples in the drop cutter path, mostly the flat end mill (no floor) on the rest heightmap mesh (96 % level triangles).

- `ProfileFloor::Zero` for `FlatEndmill`; `Triangle::is_level`; `CellTop` per `SpatialIndex` cell (`walk_rect` is the one walk).
- Sentry `the_drop_floor_changes_no_bit_g_dropfloor` 13 passed; 8 injections red.
- Lead gates: core `--lib` 2980 passed, the same 8 red; viz 735; mcp 41; cli; f140; clippy clean.
- Lead runs: benchmark `IDENTICAL`, `job.nc` byte-equal, `generate_s` 20.76 (before 21.56), wall 0:44.1. Wanaka 0.1 mm
  (`wanaka_k`): `summary.json` equal to `wanaka_i`; wall 6:27 (the implementer's run 6:19; before 7:10); peak 9.40 GiB.
- The design's stop line was missed (the i2 heightmap stage fell 30.8 %, 52.2 s to 36.1 s; the line was 50 %). Lead ruling:
  kept; the line was an estimate, the change is exact and saves about 45 s on wanaka. No skip count exists for that mesh.
- OPEN, older than this stage: `DROP_CONTACT_SLACK_MM` (1e-4 mm) has no derivation. The claim "a facet value of a
  well-conditioned triangle is below `bbox.max.z` + slack" holds in a search (largest overshoot 4.4e-6 mm). The early-out
  that was in the code before the campaign (G3), the tapered ball skip (2274ddea4) and this stage read it. A derivation
  or a counter case is owed.
- Operator question from the design: the i2 rest heightmap uses the 0.1 mm stock cell, not a cell from the tool (25 times
  more cells); a change moves the output.

## CORRECTNESS: the drop contact slack is guarded per triangle (2026-12-12)

`DROP_SLACK_DERIVATION.md`, `DROP_SLACK_FIX_REPORT.md`. `DROP_CONTACT_SLACK_MM` (1e-4 mm) had no derivation. The
derivation shows that it does not hold for a sliver, nor for a steep triangle at large coordinates (the error term
grows with the coordinate size over `|nz|`; the loader does not recentre a model). A skipped triangle was then the
true contact and the tool dropped too low. Reproduced in Rust at HEAD f15314e0c: 4 of 4 cases red; the worst gap is
1.727 mm at coordinates near 1e6 mm. The early-out G3 (`drop_cutter_can_contact`) held the fault before the campaign;
the skips of 2274ddea4 and a9bb09eb9 read the same constant.

- Fix: `Triangle` holds a private `slack_holds` flag, set in `Triangle::new` by `geo::drop_slack_holds_of`; G3,
  `can_raise` and `CellCut` read `Triangle::drop_slack_holds`. False means "evaluate". The constants of the pad
  formula have their operation count at the function. The doc said 10 km; the figure is 10 m.
- Sentry `the_drop_slack_covers_each_skipped_triangle_g_dropslack` (4 cases, red before, green after); the oracle of
  `g_dropfloor` has no early-out now (the old one kept G3 and shared the fault). Injections a to e and I5 red.
- The repo job meshes are inside the proven condition: benchmark `IDENTICAL`, `job.nc` byte-equal, `generate_s`
  21.02 (before 20.76, load 3.5); wanaka `summary.json` equal (`wanaka_l`), wall 6:28. No pin moved.
- Lead gates: core `--lib` 2981 passed, the same 8 red; viz 735; mcp 41; cli; f140; clippy clean.
- Open: `Triangle.v`, `.normal`, `.bbox` stay `pub` (about 890 readers); a write in place leaves the flag stale (no
  production code does it; two tests do). Breaks: `CellTop.all_within` is `all_slack_holds`; `point_acceptance` is in `geo`.
- Lead error: the lead ruled "no typed constant" for one slack on 2026-12-12 and did not see this one in the same proof.

## PAUSED 2026-12-12 (operator: pause to save tokens). Resume here

Nothing of this campaign runs. Nothing of it is uncommitted. Local commits not pushed: 0985780a9, 4563e7d68 and this one
(the push waits for the operator's word, because commits of the GUI flow review session sit on master before them).

- Operator rulings of 2026-12-12: (2) move the benchmark fixture to the planner defaults: yes, after checks; (3) a coarser
  rest heightmap cell: NOT to do; the tier map treatment is NOT a user choice: one planner behaviour, the lead makes it good.
- `FIXTURE_REPLAN_CHECKS.md`: `formed` gives tier 1 -18 % time but a worse surface (area above 0.15 mm 1549 to 1693 mm2).
  The fixture did not move.
- `ONE_TIER_TREATMENT_DESIGN.md`: the cause is the island stage (it gives small tier 1 components and islands over the cap
  back to the large tool), not the criterion. Design: `formed` only, speck rule, one union per tier. NEXT ACTION: one
  implementer on its edit list (one stage), then the lead runs of its section 6. The tier 1 time is open (estimate 2233 to
  2546 s against 2345.9 s); a slower result with a better surface goes to the operator.
- Before that stage starts: the GUI flow review session must have committed `rs_cam_mcp/src/response.rs`,
  `rs_cam_viz/src/ui/multitool_planner.rs`, `ui/properties/mod.rs` and the wire snapshot (its "Stage 0"), and its Agent B
  must be done with `session/compute/generation.rs`. Check `git status --short crates` and ask that session.
- Open questions for the operator: the push; `geo::Triangle` with private fields (about 300 reads, 52 files; closes the
  stale `slack_holds`, normal and bbox); the plunge guard exception (lead recommendation: no).
