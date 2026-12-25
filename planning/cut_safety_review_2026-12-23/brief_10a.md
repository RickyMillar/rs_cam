# Brief: row 10a (E-7), a lead does not cut into the rim

Base: the commit of row 16c (`git log -1`). Read first: root `CLAUDE.md`, `crates/rs_cam_core/src/dressup/CLAUDE.md`,
`refute_E.md` sections "1. E-7", "Stop rules" and "Evidence", `lead_check_E.py`. The code moved: find each site by its
name.

## Goal

`apply_lead_in_out` lifts the last point of a lead over the surface and then puts the deep point back. The move
between them cuts up to 1.63 mm into the rim of a pocket (`steep_shallow`, flat 6 mm, default values). After the
repair no lead cuts the part. Where a safe lead is not possible, the plunge or the retract of the generator stays.

## Do

1. Section 1 of `refute_E.md`, for the lead-in and for the lead-out. One test function serves both.
2. Look for the same discard in the other users of a lifted lead (links, `lead_link.rs`, the entry after the clips).
   Report each site. Repair a site only when a test shows the cut.
3. A tool that does not cut at its centre: a lead that goes away can leave a straight plunge into wood. The rule of
   rows 16a to 16c stays true: the plunge warns, or the entry pass serves it. Show one case.

## Proof

- Sentry: `steep_shallow`, flat 6 mm, defaults, a pocket with vertical walls, on whole millimetres and moved by 0.13 mm.
  No feed move goes more than 0.05 mm into the solid, measured between the ends of each move. Red before the change.
- The three injections of section 1. A sentry with no red injection is not a proof.
- Own replay on 8 random pockets or more: the worst depth into the part, before and after, for each op that takes leads.
- Seconds before and after for each program that changes. A repair adds time only for useful cutting. Stop when one
  program gets more than 1 % or 5 s slower.
- Gates: the 22 speed gate programs and the 163 board programs. Give the list of each program that changes, with the
  count of leads that went away and why.
- Tests: core `--lib` (8 known reds), the integration files that name leads, `steep_shallow`, contract and golden
  tests, viz, mcp, cli, clippy with the three features, fmt. The known reds are in `green_gate_2026-12-23/triage.md`.

## Stop rules

- A program of the wanaka job or of rivmap100 loses a lead that did not cut the part.
- A new rapid contact or a new core contact in any program.
- A red test that is not a known red and not named in section 1 of `refute_E.md`.

## Machine rules

`timeout <=900 scripts/cargo_lane.sh`, at most two cargo jobs, `-j 8`. Run independent parts at the same time. No commit.
Do not write to `~/.config/rs_cam`. Do not change `target/release` (use the profile `release-fast`). Large files go to
`~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/lead10a/`. Do not contact a library author.
Material: base CLI `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/speed/cli_16c`, gate programs `g_16c` beside it, board
project files `cut/board/fx`, board programs `cut/trace16c/b_c3`, script `cut/trace16c/board.py`.

Report: `fix_10a_report.md`. One message at the end, or at a stop rule.
