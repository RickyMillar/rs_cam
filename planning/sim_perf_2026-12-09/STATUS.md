# Simulation perf campaign: status

Entry point of the work: `HANDOVER.md`. This file has one row for each step.
Evidence: `~/.cache/rs_cam_simperf/` (not in the repository).

## Steps

| Step | State | Commit | Time before, after | Memory before, after | Identity | Open points |
|---|---|---|---|---|---|---|
| Baseline repeat (6.2) | done 2026-12-09 | none | 2:34.6 and 2:32.6 wall; `simulate_s` 81.3 and 79.5; the machine was not quiet | 1.536 GB and 1.528 GB | `base_e2089b491` = `base_e2089b491_check`: IDENTICAL | take a quiet timing pair before K0 |
| Base nets at HEAD (6.1, G-OPGOLDEN, FM1) | in progress | none | | | logs in `base_nets/` | |

## Notes

- 2026-12-09: a second lead session took the work. The first session wrote
  `HANDOVER.md` and stopped before the first work item.
