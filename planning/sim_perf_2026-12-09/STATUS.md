# Simulation perf campaign: status

Entry point of the work: `HANDOVER.md`. This file has one row for each step.
Evidence: `~/.cache/rs_cam_simperf/` (not in the repository).

## Question for the operator (item A)

Item A stopped at its stop rule. The scrub stock after A comes from the
metric route (the local stock). The scrub stock of today comes from the
playback route. On a sloped move the two routes differ, and this is older
than this campaign (the same numbers with the kernel files of `e2089b491`):

- 18 cells of the test ramp differ by up to 0.011 mm (6 mm flat tool, 0.5 mm
  cell), in both senses;
- on about 515 cells the playback route leaves `conservative_top` at the
  stock top and `machined` false.

OR4 accepts only the map differences (one `f32` rounding; one cell row on a
fractional flip, up to 2.15 mm in the test). The checkpoint meshes, the rest
stock, the gates and the carry already read the metric route. No viz file
reads `machined` of a checkpoint stock.

**Accept this difference for the scrub stock (yes or no)?** With "yes", the
lead applies `A.patch`. With "no", the two routes must agree first (a stock
change of the playback route; it needs its own ruling).

Section 8 of the hand-over says to stop the run for a missing ruling. The
lead parked item A and continued, because the operator asked for the most
work possible without supervision and no other item needs this ruling.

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
| P2 | patch file `P2.patch`, not committed (OR5) | none | simulate 30.5 s to 14.9 s + 5.7 s of carves; wall 1:19 to 1:12.7 | 1.34 GB to 1.30 GB | NOT identical: 3 header run comments in the G-code, 16 summary values (4 time-weighted numbers), the cut trace | operator decision: accept the moved numbers or not; see `P_REPORT.md` |
| Core full gate (OR3) | NOT RUN: the disk stop fired | none | | | | The build of all core test binaries with the heavy features wrote 39 GiB in 3 minutes and took the disk from 49 GB to 9.5 GB free before a test ran. The lead stopped it and deleted only the files that this build wrote (49 GB free again). `cargo sweep --time 2` finds nothing to clean. The gate needs about 60 GB free, or a ruling to prune `target/debug/deps` (145 GB). The evidence in its place: for each item the 6.1 nets, G-OPGOLDEN and FM1 against HEAD, core `--lib` (the same 8 red), viz `--lib`, mcp, the full lint, and the benchmark identity. |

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
