# Brief: row 7, stage S1 (A-3): 2D Adaptive leaves a whole pocket uncut

Base: HEAD, with `crates/` clean (`cli_5d` and `g_5d` are its programs). Rows 16k and 22 are parked and are not in the tree. Read first: root `CLAUDE.md`,
`crates/rs_cam_core/src/adaptive/CLAUDE.md` if it is there, and `design_7_8_clearing_2d.md`: section 2 S1, section 3 rows
S1.1 and S1.2, section 4 S1, section 5, section 7 A-3, and the lead rulings. Do only S1.

## The fault (the lead repeated it, 2026-12-26)

Job `~/.cache/rs_cam_lead_scratch_2026-12/design78/q50.toml`: a 40 x 40 mm pocket at X0 and an 18 x 17 mm pocket at X50 in one
2D Adaptive toolpath, default strategy, 5 mm bit. The program has no cut in the second pocket. The app says "Done" and
"0 to act on".

## Work

1. S1.1: the last search has no radius limit. One owner; delete the copy in `adaptive/search.rs`.
2. S1.2: the finding, for each cause that leaves a whole piece uncut, with a text that is true for both causes.
3. The sentry of section 4 with its three injections. It measures the emitted program, not the plan.

## Proof

- `q50.toml`: both pockets cut. The simulation shows no wood left over the floor in the second pocket, apart from the corner
  radius of the bit. The added seconds agree with the table (2m05s to about 4m20s).
- The pocket at X 0, 30, 100 and -80, and the same in Y: each one cuts.
- With the repair of S1.1 taken out and S1.2 in: the app and the G-code name the uncut pocket.
- The 22 gate programs: no byte changes. A change is a stop.
- Exact replay (`lead/cut/5d/r2.c`): 0 rapids in wood on `q50` and on the four positions.
- Gates: core `--lib` (8 known reds), viz `--lib`, mcp, cli, fmt, clippy of the changed crates. Known reds:
  `../green_gate_2026-12-23/triage.md`. Bless no golden. Save the opgolden output before and after.

## Machine rules

The same as in `brief_16k_22.md`. Scratch: `lead/cut/a3/`. Report: `fix_7_a3_report.md`. No commit.
