# Brief: rows 16k and 22, the rapids of an entry

Base: the commit of row 5d (`git log -1`). Do not start before it. Read first: root `CLAUDE.md`,
`crates/rs_cam_core/src/dressup/CLAUDE.md`, `design_16k_plunge_air.md` with the lead rulings, and `fix_5d_report.md`.

**Lead, 2026-12-26: row 16k is PARKED and is not in the tree** (design, ruling 7). Do row 22 alone, on the base `64b43e3d5`.
Each text below that needs 16k ("after 16k", "with 16k") does not apply.

Two rows, two patches, in this order.

## Row 16k: a straight plunge does not feed through its own cut

- Section 2 of the design as written, in the steps of section 3.
- The sentry of section 4 also replays 2D Adaptive, face, project curve and waterline.

## Row 22: a rapid stops 2 mm over a stock top that nobody measured

The fault (the lead repeated it, 2026-12-26): `OwnStockReplay::new` (`dressup/mod.rs`) makes a prism at the NOMINAL top when
the op has no earlier stock. `apply_entry_at` then sets `stock_top_measured` from that read. So `rapid_to_entry_top` sends
the rapid to 0.5 mm and not to `ENTRY_CLEARANCE`. Example: `pocket_6_default_now.nc`, line 16, `G0 X23.000 Y77.000 Z0.500`.
The doc of `rapid_to_entry_top` already states the correct rule: "On a nominal top the rapid stops at `+ ENTRY_CLEARANCE`".

- A read of the prism is a measured top only where this op cut the wood lower before. An uncut place has the nominal top.
- The same for the 3D Rough peck and its other entries (`adaptive3d/path.rs`).
- A top that comes from an earlier op or from a simulated stock stays measured, as today.
- The ramp or the helix still starts at the entry clearance of the operation (0.5 mm). Only the rapid stops higher, and a
  straight feed takes the rest. It meets air on a stock with the nominal thickness.
- Give the added seconds for the jobs of table 6.1 in `design_17_plunge_feeds.md` and for the 22 gate programs. The lead
  expects about 0.1 s for each first entry (inferred). More than 1 s in one job is a stop.
- A sentry: with no earlier stock, no rapid of an entry ends lower than the nominal top + `ENTRY_CLEARANCE`, except over
  the op's own cut. Injection: set `stock_top_measured` to true for each read; the sentry goes red.

## Proof for both

- Exact replay of rapids against the wood (`~/.cache/rs_cam_lead_scratch_2026-12/chkrap/`, and `rep.py` in `design16k/`):
  0 rapids in wood on each job of table E1 and E2.
- The simulation with the check of row 5d: no job gets a new `project.rapid_collision` line.
- Seconds: 16k makes no job slower than its base. Print one table: today, with row 17, with 16k, with 22.
- The 22 gate programs and the 163 board programs: list each change with its cause.
- Goldens: bless NOTHING. One stage later blesses all goldens (`../green_gate_2026-12-23/plan_2026-12-26.md`, stage C). Save
  the full output of `every_op_keeps_its_toolpath_g_opgolden` before your first edit, after 16k and after 22. List each new
  change with its row. Allowed: a rapid is lower, higher or new, and the plunge after it is shorter or longer. Each other
  change is a stop.
- Gates: core `--lib` (8 known reds), viz `--lib`, mcp, cli, fmt. Known reds: `planning/green_gate_2026-12-23/triage.md`.
  Run clippy for the crates that you change (`--all-targets`, core with the three features of root `CLAUDE.md`). The lead
  runs the whole viz crate and the workspace clippy.

- 26 contacts of 167 in the check of `fix_5d_report.md` are silent, because the wood is lower than 2.207 cells over the tip
  (row 23). So the simulation is NOT the proof that a rapid is clear. The exact replay (`lead/cut/5d/r2.c`, 0.05 mm) is.

## Stop rules

Section 5 of the design, and each stop above.

## Machine rules

- This machine ran out of memory on 2026-12-26. Use ONE cargo job at a time, `-j 6` (viz: `-j 4`), in its own scope:
  `systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=1G -- timeout 890 scripts/cargo_lane.sh <args>`.
- Other projects share the build slots. Wait for a slot. Do not stop a job that is not yours.
- No commit. Do not write to `~/.config/rs_cam`. Do not change `target/release` (use the profile `release-fast`). Large
  files go to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/16k/`. Do not contact a library author.

Report: `fix_16k_22_report.md` in this folder. One message at the end, or at a stop rule.
