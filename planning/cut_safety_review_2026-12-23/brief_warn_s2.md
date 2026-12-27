# Brief: warnings stage S2, the session holds the holder check (row 6c)

The base is `master` after row 43, or `a7cedc39c` plus the uncommitted tree of row 43: the lead says which. The files of the
two rows do not overlap. Do not touch `adaptive3d/`.

Read first: root `CLAUDE.md`, the folder files of `session/`, `diagnostics/` and of each viz folder that you edit, and
`design_21_missing_warnings.md`: section 2 "S2", section 3 (S2.1 to S2.3), section 4 "S2", section 5, section 7 and the lead
rulings. S1 is done (`fix_warn_s1_report.md`): its fold on `(id, toolpath_id)` and `export.not_simulated` exist. Line numbers
of the design can have moved: find each site by its name.

## Goal

A holder strike that the mesh check found is in the exported header on each door (GUI, MCP, CLI, browser), also with no
current simulation. A check that no longer fits the op, the tool, the setup, the machine or the stock reads as "not checked".

## Do

- S2 of section 2, as written. First list each input that `collision_check_with_index` reads, with the stamp part that names
  it, in the report. An input with no part is a stop.
- The parameter goes from every reader. No old signature stays beside a new one.
- `export.not_simulated` says "holder not checked". When the session holds a current mesh check of the op and no simulation,
  that text is not true for the holder. Propose the text in the report; do not add a second warning.
- The export starts no check by itself.

## Proof

- The S2 sentry with its four injections, on the GUI, MCP and CLI doors. Red first. Restore each file, prove it with `cmp`.
- G-code: the 22 gate programs of `speed_gate.py` against `g_cp43`. Only comment lines may differ. Name each new line.
- A job with a clean mesh check gets no new line.
- Gates: the sentries that the S2 rows of section 3 name, core `--lib` parts `session` and `diagnostics`, viz `--lib`, mcp, cli,
  the web type check, clippy, rustfmt. Known reds: `triage.md` and the list in `brief_warn_s1.md`.

## Stop rules, machine rules, report

As in `brief_warn_s1.md`, and the S2 rule of section 5. Scratch: `lead/cut/w2/`. Report: `fix_warn_s2_report.md`. Bless nothing,
commit nothing.
