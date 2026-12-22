# Web UI prototype project

Status: active, started 2026-12-22. Owner: the lead session. The operator is away and tests at the end.

## Goal

A clickable prototype of the whole app in the chosen direction, good enough for the operator to test with real tasks.
It is a design prototype. It does not cut, and it does not replace the desktop app.

## Limits

- UI only (operator, 2026-12-22). No engine host work, no core work, no change under `crates/`.
- No commit until the operator asks. No publication outside this PC.
- No chat box in the app. Calm look, no text clutter.
- One design agent at a time.

## Stages

| Stage | Content | Done when |
|---|---|---|
| 1 | `r3.html`: Toolpaths and Simulation, dependency lines, run progress (`ROUND3_BRIEF.md`) | the proof list of the brief passes and the lead reviews each picture |
| 2 | Real numbers from `rivmap100` (`data/`) in each chart that has a source | each sample value is labelled, and the rest match `data/` |
| 3 | Setup workspace: stock, datum, tools, machine, pins, flip | the audit areas A02 and A03 have a row each in the coverage table |
| 4 | Readiness and export; add an operation; empty, error and refused states | the audit areas A04 and A09 have the same |
| 5 | Lead review: use the page as the operator would, at 1280 and 1920, with 4 and 14 operations; send faults back; repeat | no open fault that stops a test task |
| 6 | `TEST_GUIDE.md`: short tasks, what is real, what is sample data, known gaps | the lead completes each task in a real browser |

## Ready for the operator when

1. Stage 6 is complete.
2. A script checks each control and each keep-list item, and it passes.
3. The open questions are few and each one has a recommendation.

## Log

- 2026-12-22: the direction is chosen (B look, A hover). The round three brief is with the design agent.
- 2026-12-22: round three accepted with 10 faults (`REVIEW3.md`). Stage 2 is complete with it: the charts use `data/`.
- 2026-12-22: Setup workspace accepted (stage 3) with 10 open faults (`REVIEW4.md`); F11 and F12 are closed. `stable/` has this version. 929 checks pass (run by the agent; the lead ran 755 before F11 and F12).
- 2026-12-22: the 10 faults are fixed. The rest of Toolpaths, and Readiness with export, are built. 1575 checks pass (lead run).
  The lead found 8 new faults (`REVIEW5.md`). `stable/` keeps the older version until H1 and H2 are fixed.
- 2026-12-22, 21:40: H1 and H2 are fixed and verified by hand. 2083 checks pass (lead run). `stable/` has Toolpaths, Readiness and export.
- 2026-12-22: the shell and the states are built (stage 4 complete). 2515 checks pass (lead run). The lead found 3 faults (`REVIEW6.md`).
- 2026-12-22: J1 to J4 are fixed. All 2846 checks pass (lead run). The lead did each of the 12 tasks of `TEST_GUIDE.md` in Chrome at 1600x900, with no page error.
- 2026-12-22, now: **ready for the operator to test.** `stable/` has this version. Open `/guide`.
- 2026-12-23: the operator accepts all four recommendations of `TEST_GUIDE.md` (D10 to D13 in `DECISIONS.md`). The sketch already works this way. The feedback on the 12 tasks is still open.
