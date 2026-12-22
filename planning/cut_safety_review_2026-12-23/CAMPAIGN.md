# Search for cutting errors, one group of operations for each agent (2026-12-23)

Operator go: 2026-12-23. Question: does the emitted G-code of each operation do something that ruins a part or breaks a
tool? This file is the brief of each agent. Each agent writes ONE file here: `findings_<group>.md`.

## Groups

| Group | Operations |
|---|---|
| A | face, pocket, adaptive, zigzag: levels, entries, islands, links, rest from an earlier tool |
| B | profile, trace, chamfer, v_carve, inlay, inlay_plug: side and offset, tabs, lead-in, depth of the V, the fit of the plug |
| C | drill, bore, alignment_pin_drill, project_curve, and the export: post formats, tool change, safe Z, arcs, setups with another face up or a turn |
| D | adaptive3d: both strategies, rest roughing after a larger tool, entries, stay-down links, a tool that does not cut at its centre |
| E | drop_cutter, scallop, waterline, pencil, unified_finish, steep_shallow, ramp_finish, spiral_finish, radial_finish, horizontal_finish |

## What counts as a finding

1. The cutter goes into the part: under the model or the drawing depth, or on the wrong side of a line.
2. A rapid move (G0) goes through material, a clamp or a stock that an earlier toolpath left.
3. A straight plunge into material at the cutting feed, or by a tool that does not cut at its centre.
4. A pass takes much more depth or width than the values of the operation state.
5. The shank or the holder meets material, and no warning says so.
6. An area that the operation must cut stays uncut, and no warning says so.
7. The feed, the spindle speed or the tool number in the G-code is not the stated value, or a unit is wrong.
8. The operation accepts a value that makes no sense (negative, zero, very large) and writes bad motion.

Not findings: style, speed of the program, names, "could be nicer", a refusal with a clear reason, a warning that the
app already gives. A thing that the app states in a warning is known to the operator.

## How to work

1. Read the folder `CLAUDE.md` of the code for your operations first. Then make small jobs and measure the G-code. Read
   the generator only to find the cause, or to find a case that the code does not handle.
2. The program: `CLI` (its path is in your prompt). `CLI run --list-ops`, `CLI run <op> --list-params`. Example:
   `CLI run scallop --input fixtures/terrain_small.stl --tool ball_nose:6 --tool-set flute_count=2 --tool-set
   centre_cutting=yes --tool-set cutting_length=60 --tool-set stickout=70 --set feed_rate=2000 --set plunge_rate=500 -o x.nc`.
   For more than one toolpath (rest cuts, setups, clamps, boundaries) write a project file and use `CLI project JOB.toml
   --emit-gcode x.nc --output-dir D`. A small two-sided example is `web/checks/fixture/testpiece_mini.toml`; copy it.
3. `nc_check.py` in this folder is an independent simulator that uses no code of the product. Read its first lines.
   Do not change it; if it is wrong, say so in your file. The frame: `CLI run` puts 5 mm of stock on each side and Z 0
   on the top of the stock, so `terrain_small.stl` needs `--stock 0,0,-57.5652,110,83.3264,0 --shift 5,5,-57.56521606`.
   A gouge over the whole part is a wrong frame, not a finding.
4. Try the difficult cases first: a slot as wide as the tool, a corner smaller than the tool, an island near a wall,
   nested loops, an open line, two regions that touch, a very thin wall, a drawing with a wrong direction, a depth that
   is not a multiple of the pass, a depth of one pass, stock over the model top, a model at an offset origin or below
   zero, a tool larger than the region, a boundary with a keep-out, a tapered ball, a bull nose, a V-bit with a flat.
5. Try to disprove each finding before you write it. Open the G-code at the line. Do the calculation by hand with the
   tool shape. Repeat with `--cell 0.1`. Look at the model there. Check if a warning, a doc comment, a sentry test or a
   ruling in `planning/` says that it is intended. Run `git log -S` on the rule if you are not sure.
6. Known and not to report: the rows of `planning/web_ui_audit_2026-12-22/DEFECTS.md`, the open items of
   `planning/multitool_2026-11-26/ROADMAP.md`, and the failing tests in
   `planning/gate_baseline_2026-12-20/HEAD_096785660_core_full_gate_reds.md`.

## Limits

- No cargo command. No change under `crates/`, `web/` or any file that you did not make. No git write.
- Your own work folder is `W` (in your prompt). Write only there, and your one findings file here.
- The machine is shared with a long test run: one `CLI` process at a time, with `--memory-limit 3GiB` and `timeout 120`.
  Small models only. Python: `uv run --offline --with numpy --with numba --with trimesh --with shapely python ...`.
- Do not write to `~/.config/rs_cam`.

## The findings file

First a table: ID (for example `D-1`), operation, what happens in one sentence, the size in mm, severity
(`part`, `tool`, `quality`), and how sure you are. Then for each finding: the exact commands to repeat it, the G-code
lines, the calculation by hand, the cause in the code (file, function) or "not found", what the product says in its
warnings, and the best argument AGAINST the finding. At the end: the list of cases that you tried and that are correct,
with one line each, so that the next person does not repeat them. Prose: short sentences, active voice.

A second agent then tries to disprove each finding. The lead repeats each one that stays before a fix.
