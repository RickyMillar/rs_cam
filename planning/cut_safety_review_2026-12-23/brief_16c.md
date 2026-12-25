# Brief: row 16c, Trace takes the shared ramp

Base: `305a9c1ee`. Read first: root `CLAUDE.md`, `design_16_centre_core_descent.md` (Part B, sections 4, 7, 8, 9),
`fix_16ab_report.md`, `fix_16f_report.md`. The code moved after the design: check each line number.

## Goal

A bit that does not cut at its centre does not go straight down into wood in a Trace, where the drawn line has
the extent that the core needs. No other program changes.

## Do

1. Part B of the design. One owner stays: `EntryContract::dressup_style(stated, centre_core)` (row 16a). Do not
   add a second place that chooses the style.
2. A new sentry for row 16f: the later plans of 2D Adaptive do not run for a tool that cuts at its centre.
3. A line that is too short keeps the straight descent, with one warning and one count. The job always exports.

## Proof

- The red tests and the injections 1, 3 and 4 of section 8.
- The K5 test at line 263 (`a_straight_plunge_op_with_a_no_tool_warns_on_each_deep_plunge`) changes. Commit
  `b9bf55844` set it from plan rule K4. State the old and the new expected value: the operator gets the list.
- Each ramp point lies on the drawn line, on open and closed lines, and with arcs.
- Trace with a bit that cuts at its centre: byte-equal. Trace of 1 mm or less with a core bit: byte-equal.
- Own swept replay of the core: depth of the core in wood, before and after, on 8 lines or more (open, closed,
  short, long, with a corner, a circle under and over 8 mm).
- Speed: a table with the seconds for each line. The estimate is 1.8 s for each entry deeper than 1 mm.
- Gates: the 22 speed gate programs and the 163 board programs must be byte-equal.
- Tests: core `--lib` (8 known reds), the entry and catalog integration files, viz, mcp, cli, clippy, fmt.

## Stop rules

Those of section 9 of the design, and: any red test that is not a known red and not named here.

## Machine rules

Use `scripts/cargo_lane.sh` with `timeout`, at most two cargo jobs, `-j 8`. Run independent parts at the same time.
No commit. Do not write to `~/.config/rs_cam`. The library authors are not to be contacted.
Report: `fix_16c_report.md`. One message at the end, or at a stop rule.
