# Brief: row 5d, the simulation reports a rapid hit only when wood is under the tool

Base: the last commit of rows 15c, 15e and 17 (`git log -1`). Read first: root `CLAUDE.md`, the `CLAUDE.md` of
`crates/rs_cam_core/src/{stock,dexel_stock,diagnostics}/`, and `design_5d_false_rapid.md` with the lead rulings at its end.

## Goal

Remove the false `Rapid move hits stock` beside a groove wall. This check is the last one before a crash: no true hit of
today may become silent. Stop when you are not sure.

## Do

- Section 2 as written, in the steps of section 3. Hand over steps 2 to 4 as one change.
- No motion, no planner read, and no nut, holder or shank check changes.

## Proof

- The sentry of 4.1 with its table, and the six injections of 4.3. Each goes red, and you restore each file.
- The existing sentries of 4.2 stay green with no change of an expected result. Only the G-STALETOP test moves. Give its
  old value, its new value and the reason.
- The counts of section 6 with the new CLI. Then the 16k programs of section 10 (`*_16k.nc` in
  `~/.cache/rs_cam_lead_scratch_2026-12/design16k/`): state the count at the job cells.
- An own check against the exact replay `~/.cache/rs_cam_lead_scratch_2026-12/chkrap/r.c`: 6 programs or more that have a
  TRUE rapid contact, made by a change of the program (a rapid lowered 0.3 mm into the floor, a rapid moved 0.3 mm into
  the wall). The new check reports each one.
- Speed gate: 22 programs, motion byte-equal. `simulate_s` on rivmap100, three runs of each binary in turn.
- Gates: core `--lib` (8 known reds), viz `--lib`, mcp, cli, the prefix-cache sentries, fmt. Known reds:
  `planning/green_gate_2026-12-23/triage.md`. The lead runs clippy and the whole viz crate.

## Stop rules

Section 5. Also: a true contact of your own check that gives neither a warning nor the information line.

## Machine rules

- This machine ran out of memory on 2026-12-26. Use ONE cargo job at a time, `-j 6` (viz: `-j 4`), in its own scope:
  `systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=1G -- timeout 890 scripts/cargo_lane.sh <args>`.
- Other projects share the build slots. Wait for a slot. Do not stop a job that is not yours.
- No commit. Do not write to `~/.config/rs_cam`. Do not change `target/release` (use the profile `release-fast`). Large
  files go to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/5d/`. Do not contact a library author.

Report: `fix_5d_report.md` in this folder. One message at the end, or at a stop rule.
