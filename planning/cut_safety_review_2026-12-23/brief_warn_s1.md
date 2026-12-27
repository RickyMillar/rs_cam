# Brief: warnings stage S1, a program that nobody simulated says so (row 21)

**Update of 2026-12-27.** The base is `master` after row 5l. The "before" CLI is
`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/speed/cli_r5l`, the "before" programs are in `g_r5l` beside it. Line numbers
of the design can have moved: find each site by its name. Known reds now, all from before this row: viz
`no_surface_matches_a_limit_p29_10`, `g_readylimits` (1), `b6` `a_thin_chip...`; core `--lib` as below. A test that is not
in this list and not in `triage.md` is yours. Nobody else changes code while you work.

Base: the last commit of rows 15c, 15e and 17 (`git log -1`). Read first: root `CLAUDE.md`,
`crates/rs_cam_core/src/diagnostics/CLAUDE.md`, `session/CLAUDE.md`, and `design_21_missing_warnings.md`: section 2 "S1",
section 3 (S1.1 to S1.3), section 4 "S1", section 5, section 7, section 11 and the lead rulings.

## Goal

An exported program with no current simulation has one line that says it. The line also says that the rapids and the
holder are not checked. Today no line says that.

## Do

- S1 of section 2, as written, with rulings 1 and 2: class Machine, and `cli job` gets the one fixed line from the same
  constructor.
- The browser dialog shows each warning and each caution that it receives. Today it hides them.
- Row 5d (the false rapid warning) is NOT in this stage. Do not change the rapid check.

## Proof

- The sentry of section 4 with its four injections. Each injection goes red, and you restore each file.
- G-code: for 6 programs or more, with and without a simulation, only comment lines differ from the base CLI. A move, a
  feed or an rpm that differs is a stop.
- A program with a fresh simulation of each op does not get the new line.
- Each test of section 11 that you change: list the old value, the new value and the reason. A test of
  `unmodeled_findings` stays.
- Gates: the S1 sentry, `command_registry_completeness`, core `--lib` (8 known reds), viz `--lib`, the viz tests of
  section 11, mcp, cli, the web type check, fmt. Known reds: `planning/green_gate_2026-12-23/triage.md`. The lead runs
  clippy and the whole viz crate.
- One screenshot of the browser dialog with no simulation. Put it in the scratch folder, not in the repository.

## Stop rules

Section 5: the general rule, the S1 rule, and "a door refuses to generate or export". Also stop on a red test that is not
in `triage.md` and not in section 11.

## Machine rules

- This machine ran out of memory on 2026-12-26. Use ONE cargo job at a time, `-j 6` (viz: `-j 4`), in its own scope:
  `systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=1G -- timeout 890 scripts/cargo_lane.sh <args>`.
- Other projects share the build slots. Wait for a slot. Do not stop a job that is not yours.
- No commit. Do not write to `~/.config/rs_cam`. Do not change `target/release` (use the profile `release-fast`). Large
  files go to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/w1/`. Do not contact a library author.

Report: `fix_warn_s1_report.md` in this folder. One message at the end, or at a stop rule.
