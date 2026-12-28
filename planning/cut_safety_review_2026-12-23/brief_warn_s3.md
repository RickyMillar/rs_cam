# Brief: warnings stage S3, the header names the warnings of the simulation triage (rows 6d and 6a-3)

Base: the commit of rows 59 and 58 (`git log -1`). Base CLI: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/speed/cli_r59`. Read first: root `CLAUDE.md`, the `CLAUDE.md` of `session/`, `stock/` and
`diagnostics/`, `design_21_missing_warnings.md` (section 2 "S3", sections 3, 4 "S3", 5, 10, and the lead rulings), and
`fix_warn_s2_report.md` (stage S2 is on master, and S3 uses its names).

## Goal

Five warnings that only the simulation triage makes reach the G-code header and each export door:
`project.link_cuts_stock`, `project.entry_load`, `project.rough_leaves_islands`, `project.crosses_standing_material`,
`project.plunge_class_load`. Today the GUI shows them and the program does not.

## Do

1. Profile `simulation_triage_with_report` on rivmap100 (release build, the fixture in `planning/fixtures/`). Write the
   numbers down before you change code. Make it cheaper only where the profile shows a clear part and the result stays
   equal. Row 6a-3 is app speed, so do not spend long on it.
2. `session/triage_memo.rs` as designed: one memo, one key. The GUI cache gives its triage half away. The GUI, the
   per-op diagnostics and the export walk read the same `Arc`.
3. The export walk reads the own findings of each emitted op, only when the simulation of that op is fresh. The class
   table decides which finding writes a line. Add no list of ids.
4. Ruling 3: the detail of the rapid collision row names the count of holder contacts, only when it is above 0:
   `N rapid move(s) go through stock, K by the holder`.

The design is from 2026-12-26. Find each site by its name. If the code differs from the design in a way that changes the
decision, stop and tell me.

## Proof

- `the_header_names_each_triage_warning_g_triageheader`: one case for each of the five ids, through the real export door.
  The four injections of section 4 go red; restore each file (`cmp`). A case for ruling 3 with K = 0 and K > 0.
- The build count of the memo is 1 for one edit that the GUI, the diagnostics and the walk all read.
- G-code: for the 6 jobs of `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/55/` against the base CLI, only comment lines
  differ. List each new line. Look at each new line on a real job and state if it is true: a false Machine or Part
  warning teaches the operator to ignore the true one.
- The time of one edit on rivmap100 before and after, on the path that keeps the simulation and on the path that drops it.
- Gates: the new sentry, `g_frametime`, `g_rapidframe`, `the_gui_adopt_reads_the_rough_coverage_g_roughcov`, core `--lib`,
  viz `--lib`, mcp, cli, core clippy, `rustfmt --check` of your files. The lead runs the full check.
- Known reds: `fix_27_report.md` section 6, `fix_55_report.md` section 7, `fix_59_58_report.md` section 5, and `planning/green_gate_2026-12-23/triage.md`.

## Stop rules

- A cutting move, a feed or a rapid of a program changes.
- The evidence of the GUI holds a part that the session does not hold.
- One edit on rivmap100 costs more than before the stage.
- A door refuses to generate or export.
- A red test that is not in a list above, and that is green with your change switched off.

## Machine rules

As in `brief_55.md`. One cargo job at a time, through `scripts/cargo_lane.sh`, with `timeout`. No commit. Large files go
to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/w3/`. Keep each Bash call short, start long jobs in the background with
a log, and give each `rg` a path.

Report: `fix_warn_s3_report.md` in this folder. One message at the end, or at a stop rule.

## Lead decisions, 2026-12-29 (after the first stop, `fix_warn_s3_report.md`)

1. The rough coverage readings move from the GUI view into the session, as step 1 of this stage. The session keeps the
   readings and no checkpoint. The reason: today a GUI export can never write `project.rough_leaves_islands`, and a CLI
   export can.
2. `triage_held` reads the stored run only when the given trace is the trace of that run. Else it reads empty evidence
   plus the holder checks.
