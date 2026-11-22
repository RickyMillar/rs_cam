# Memory defect and memory use, 2026-11-23

Investigation only (an agent of the lead session). No source file changed. No build.
Binary: `target/release/rs_cam_cli` (2026-11-22 12:47, `strip = "symbols"`). Evidence files:
`/tmp/claude-1001/-home-ricky-personal-repos-rs-cam/ce846d39-41d4-4e44-be56-d5dd5295a423/scratchpad/memrepro/`
(`$D`, RAM-backed: copy what you need). [M] = measured. [I] = inferred.

## The defect

Job `planning/rivmap_block_job/nz_wanaka_21_lead_proposal.toml`, setup "3 Front", op "Front 3D rough"
(3D Adaptive, id 21, 6 mm end mill, from remaining stock). At `depth_per_pass` 5.532 the setup exports.
At 3.0 the process grows past 16 GB right after the log line
`P46 strip pass: left pieces that a shipped cut reached reached=730 removed=203 still_standing=527`.
The first run had no cgroup cap: it reached about 36 GB and the kernel OOM killer stopped the operator's
terminal session. Every later run used `systemd-run --user --scope -p MemoryMax=16G -p MemorySwapMax=0`.

## Summary

- Root cause [M + I]: about 2 s after the P46 line, the main thread fills one `Vec` of `i32` point pairs at
  about 1.75 GB/s until the cap kills the process. The pairs are one short 0.1 mm-step sequence that
  repeats without end. This matches the unbounded `while node_id != last_node_id` contour walk in
  `i_overlay` 4.0.7 `core/extract.rs:153`, the boolean engine under `geo` [I]. The only `geo` boolean
  caller after the strip pass is `rest_regions::left_regions` (`crates/rs_cam_core/src/adaptive3d/rest_regions.rs:40`) [I].
  The trigger is one degenerate set of left pieces at depth 3.0, not the number of levels or pieces:
  depth 2.766 has 5 levels and finishes [M].
- `--memory-limit` [M]: it does stop a job inside an op (at 320 MiB, "1 Back" stopped on level 1 of 7 of op 1).
  In the defect the budget flag is set but nothing reads it: the loop is in a third-party library, and the
  code after the `check_cancel` before `strip_pass` (`path.rs:1742`) has no further check.
- New against the 2026-10 memory programme [I]: the core session path still keeps the old simulation result
  while it runs the next one (finding M1 was fixed only in the GUI view). Each Simulate step peaks higher.
  The S5 prefix memo never hits on this job (8 lookups, 0 hits) [M].

## Peak RSS (`/usr/bin/time -v`)

| run | peak RSS | phase at the peak |
|---|---|---|
| 3 Front, depth 5.532 | 7 297 088 kB | closing simulation |
| 3 Front, depth 4.0, ops 23-24 skipped | 7 355 524 kB | closing simulation |
| 3 Front, depth 2.766, ops 23-24 skipped | 7 444 056 kB | closing simulation |
| 3 Front, depth 3.0 | last sample 15 703 672 kB, then OOM kill | `left_regions` loop |
| 1 Back | 12 921 356 kB | closing simulation (8th of 8) |

"1 Back", per simulation step [M]:

| sim | held before (MiB) | peak (MiB) | peak − held |
|---|---|---|---|
| 1 (no old result held) | 337 | 3 876 | 3 539; held after 2 984 |
| 2 | 3 148 | 5 895 | 2 747 |
| 3 | 3 552 | 6 920 | 3 368 |
| 4 | 4 361 | 7 366 | 3 005 |
| 5 | 4 684 | 7 732 | 3 048 |
| 6 | 5 099 | 9 467 | 4 368 |
| 7 | 6 464 | 11 329 | 4 865 |
| 8 (closing) | 7 162 | 12 618 | ~5 450 |

Cause [I]: `ProjectSession::run_simulation_memoized` (`session/compute/simulation.rs:253-352`) keeps
`self.simulation` until `store_simulation` at the end, so each run overlaps the old result.

## Depth samples, op 21

| depth/pass | Z levels | P46 reached / removed | P46 → "complete" | peak RSS | result |
|---|---|---|---|---|---|
| 5.532 | 3 | 255 / 54 | 8.5 s | 7 297 088 kB | exit 0 |
| 4.0 | 3 | 475 / 121 | 11.5 s | 7 355 524 kB | exit 0 |
| 3.0 | 4 | 730 / 203 | never | 15 703 672 kB, then OOM | killed |
| 2.766 | 5 | 610 / 121 | 16.6 s | 7 444 056 kB | exit 0 |

## Options, best value first

| # | option | gain | effort | toolpath |
|---|---|---|---|---|
| 1 | Raster `left_regions`: OR the piece cells into one planner grid, dilate 1 cell, clip to the boundary on the grid, one marching-squares pass | removes the loop class [I] | small-medium | op motion unchanged; rest regions ±1 cell |
| 2 | CLI watchdog in the budget thread: flag set and RSS still rising for ~1 s → print the budget message and exit | a clear error for any loop, third-party too | small | none |
| 3 | Drop the old simulation before a run | 1 Back ~12.3 → ~7.6 GiB; 3 Front ~7.0 → ~5.3 GiB [I] | small | none (check no reader during the run) |
| 4 | `RLIMIT_DATA` from the flag | abort at the limit, poor message | small | none |
| 5 | One chokepoint for `geo` booleans with input snap and dedupe | lower risk, no proof | medium | small; op goldens |
| 6 | Upgrade `i_overlay` | unknown | small to check | small |
| 7 | `check_cancel` after the tail steps | none for this defect | trivial | none |
| 8 | Spill to disk | low: the peak is two results overlapping | large | none |
| 9 | A coarser grid | large | small | yes (not recommended) |

## Limits

- The exact `geo` call inside `left_regions` is not named. One run with a symbolized build
  (`CARGO_PROFILE_RELEASE_STRIP=false`) under `$D/bin/gdbrun.sh` would name it.
- The split of memory inside one simulation is not measured.
- The GUI runs under a 28 GB cgroup (`MemoryMax=28G` in the MCP proxy command), which is more than this PC
  can spare with other programs open.

## Shared-PC note

`pgrep -f 'rs_cam_cl[i] project'` inside a `zsh -c` wrapper matches the wrapper itself. Use `pgrep -x rs_cam_cli`.
