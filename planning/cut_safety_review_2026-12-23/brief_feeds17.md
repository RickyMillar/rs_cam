# Brief: rows 15c, 15e and 17 (the spindle limit, the size edge, the straight plunge)

Base: the commit of stage S1 (`git log -1`). Read first: root `CLAUDE.md`, `crates/rs_cam_core/src/feeds/CLAUDE.md`,
`design_17_plunge_feeds.md` in full, with the lead rulings at its end. Find each site by its name.

## Answers of the operator (2026-12-26)

- The chart for a straight plunge and a drill is **Sienci Regular**. Step 4 of the edit list is thus answered: go on.
- "Ramp Down" serves only as the vertical rate of a ramp and as an upper limit. This replaces the rulings Q3, Q4 and B5
  for a straight plunge. Add this replacement, with its date, to `planning/extrapolation_2026-09-24/RULINGS.md`.
- Bits above 6.35 mm keep their value. The card says that no source prints a straight plunge for them.
- A stored rpm above the stated ceiling gives an export warning (one finding, one line). It never refuses.

## Do, in this order

1. Row 15c: steps 1 to 3 of the edit list, and the export warning.
2. Row 15e: step 8.
3. Row 17: steps 5 to 7.
4. Step 9.

Write one patch file for each row in your scratch folder, so that the lead can make one commit for each row.
Row 16k (the straight plunge through air) is a later stage. Do not touch `src/dressup/`.

## Proof

- Sentries 4.1, 4.2 and 4.3, with the eight injections of 4.4. Each one goes red.
- FM1: no cell moves for 15c and 15e. For 17: only plunge and drill cells of flat bits to 6.35 mm move, and each one
  goes down. Give the count and three examples with the hand calculation (advance per turn x rpm).
- The list of each Suggest value that moves, on the shapes of section 6.1, with the seconds before and after.
- Existing projects: a stored feed does not change by itself. Show it on one saved project.
- Each new number is in a source file of the repo, with file and line. `CREDITS.md` names Sienci if it does not yet.
- Tests: the gates of the edit list, core `--lib` (8 known reds), viz `--lib`, mcp, cli, clippy with three features, fmt.
  Known reds: `green_gate_2026-12-23/triage.md`. The lead runs the viz integration tests.
- An expected value of an old test changes only with the operator decision above as its reason. List each one with the
  old value, the new value and the calculation.

## Stop rules

Section 5, rules 2 to 7. Also stop when a cutting feed, an rpm with no stated ceiling, or a ramp feed changes.

## Machine rules

- ONE cargo job at a time, `-j 6`, in its own memory scope:
  `systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=1G -- timeout 890 scripts/cargo_lane.sh <args>`.
- Do not build the viz integration tests, except the files that the design names. One crate for each test command.
- No commit. Do not write to `~/.config/rs_cam`. Do not change `target/release` (use the profile `release-fast`).
- Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/f17/`. Do not contact a library author.
- Base CLI `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/speed/cli_s1`; the design scripts are in `design17/`.

Report: `fix_17_feeds_report.md` in this folder, in Simplified Technical English. One message at the end, or at a stop.
