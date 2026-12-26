# Brief: row 29, 2D Adaptive drills dots along a wall

Base: the commits of A-3 (row 7, S1) and of row 22 (`git log -3`). Do not start before them; `crates/` must be clean.
Read first: root `CLAUDE.md`, `crates/rs_cam_core/src/adaptive/CLAUDE.md`, `adaptive/geodesic/CLAUDE.md`, and
`design_29_wall_dots.md` with the lead rulings. Do the whole design: step A, then step B.

## Work

1. Step 0 to step 5 of the edit list, in that order. Save `29a.patch` after step A and before the first edit of step B.
2. The sentry of section 4 with its five injections, on the emitted G-code. Restore each file and compare it with `cmp`.
3. The base programs come from a CLI of the base commit. Build it first and keep it as `cli_base`.

## Proof

- `six5`, `six6`, `q50` (`~/.cache/rs_cam_lead_scratch_2026-12/chk_a3/`), `six635`, `six4` (`.../design29/`): one table with the cycles,
  the `nc-time` before, after step A and after step B, and the wood over the floor for each pocket (`chk.py`; `job.py` rewrites its
  files when you import it, so copy the folder first). Each job is faster. No pocket keeps more wood.
- Exact replay: 0 rapids in wood, no cut past a wall, no cut below the floor.
- `six635`: the wall cells that no cut sweeps go to the level of a corner radius alone, or a finding names them.
- The 22 gate programs: list each change. A slower one is a stop, except for wood that stayed before.
- Load: no new red in the pass-load and link-load sentries. Give the peak step load of the five jobs before and after.
- The same for one job with a core tool, one rest job, one with `slot_clearing` and one Geodesic Adaptive job. The designer only read these.
- The planning time of the five jobs before and after. More than 10 % slower is an open point for the lead, not a stop.
- Goldens: bless nothing. Save opgolden before and after, and list each new change with its cause.
- Gates: core `--lib` (8 known reds), the sentries of both `CLAUDE.md` files, viz `--lib`, mcp, cli, format, clippy of the changed crates.
  Known reds: `../green_gate_2026-12-23/triage.md` and section 6 of the design.

## Machine rules

The same as in `brief_16k_22.md`. Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/29/`. Report: `fix_29_report.md`. No commit.
