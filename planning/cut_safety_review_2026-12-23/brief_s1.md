# Brief: stage S1, a core tool starts its ramp at the wood that stands, and each fold holds the core rule

Base: the commit of row 10a (`git log -1`). Read first: root `CLAUDE.md`, `crates/rs_cam_core/src/dressup/CLAUDE.md`,
`design_16_rest.md` (section 2 "S1", the S1 rows of sections 3, 4 and 5, evidence "16e" and "holds_core_dwell", and the
lead rulings). Find each site by its name.

## Goal

Two changes in one stage, because the first pays for the second.

1. Row 16e: from the second pass on, the ramp of a bit that does not cut at its centre starts at the wood that stands,
   not at the stock top. It saves about 1.5 s for each 3 mm of air above a pass.
2. The dwell check of row 16c applies to each operation. `RampFold::holds_core_dwell` goes away. Without the check,
   one-pass Pockets press the centre 1.37 to 1.57 mm into wood (limit 1.00), and 12 of 30 Profile shapes 1.03 to 2.80 mm.

The operator accepts 0.05 to 0.30 s more for a ramp entry (0.60 s in a zigzag) for the second change (2026-12-26).

## Do

- Section 2 "S1", as written. Adaptive3d stays as it is: its new field is `None`.
- The straight plunge of a bit that cuts at its centre (row 16k) is NOT in this stage.
- A shape of row 16h can still press the core over the limit. List these shapes and their values. Do not repair them.

## Proof

- S1a, S1b and S1c of section 4, with the four S1 injections. Each injection must go red. In S1b the test must assert
  that the boundary really clips the path. The two boundary cases of the designer did not clip.
- Own replay on 12 shapes or more, with tabs, a boundary, remaining stock, 1 to 4 passes: core contact, rapid contact,
  removed wood and seconds, before and after. Name the wood that each straight feed meets above its ramp start: 0.
- Seconds: no job with 2 or more passes gets slower. A one-pass job stays in the accepted range.
- Gates: the 22 speed gate programs and the 163 board programs, with a list of each change. The wanaka programs and
  rivmap100 stay byte-equal, unless a listed op is a Pocket, Profile or Trace with the core bit.
- Tests: the gates of steps 1 and 2 in section 3, core `--lib` (8 known reds), viz `--lib`, mcp, cli, clippy with the
  three features, fmt. Known reds: `green_gate_2026-12-23/triage.md`. The lead runs the other viz tests.

## Stop rules

The S1 rules and the first three rules of section 5. Also stop on a red test that is not in `triage.md`, unless it pins
a start at the stock top for a core tool in pass 2 or later: then list it with the old value, the new value and the proof.

## Machine rules

- This machine ran out of memory on 2026-12-26 and the session died. Use ONE cargo job at a time, `-j 6`, and put it in
  its own scope:
  `systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=1G -- timeout 890 scripts/cargo_lane.sh <args>`.
- Do not build the viz integration tests. One crate for each test command.
- No commit. Do not write to `~/.config/rs_cam`. Do not change `target/release` (use the profile `release-fast`). Large
  files go to `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/s1/`. Do not contact a library author.
- Material: base CLI `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/speed/cli_10a`, gate programs `g_10a` beside it,
  board project files `cut/board/fx`, board programs `cut/trace16c/b_c3`, script `cut/trace16c/board.py`.

Report: `fix_s1_report.md` in this folder. One message at the end, or at a stop rule.
