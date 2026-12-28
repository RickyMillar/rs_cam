# Brief: rows 51 and 37 (added material on an edge, the peak of a core contact)

Base: the commit of rows 48, 49 and 64. One agent, no commit. Report: `fix_51_37_report.md` in this folder.
Scratch: `~/.cache/rs_cam_lead_scratch_2026-12/lead/cut/51/`.

## Part A: row 51

The contract is `design_65_62_51.md`: section 2 "Row 51", section 3 stages 1a to 1d, section 4 (sentries and injections), section 5, section 6.
Lead additions:
- Also a stop: `rest` or `front` gets a new rapid strike or a new warning. The rule makes more nodes of the epoxy solid, and a rapid beside it can read as a strike.
- Give the planning and simulation time of `front` before and after.

## Part B: row 37

The contract is `design_42_44_37.md`: section 2 "Row 37", section 3 stage 1, section 4 "Row 37", section 5 rule 1.
Lead additions:
- List each warning that is new on the six jobs of `../../` lead scratch `cut/59/jobs/` (`cut/59/run.sh SIDE CLI NAME RES`; `rest`, `front` at 0.2, others 0.5) and on the 22 gate programs, with the place,
  the contact height and the limit. Replay two of them with code of your own: is the contact real?
- The G-code body of each program is byte-equal. Only `(WARNING ...)` lines can be new.
- Time: compare the simulation time of `rest` at 0.2 mm and of rivmap100, three alternating pairs. The limit is 3 %.

## Gates

Core `--lib`; the test files of design section 5 (row 51) and of "Tests that can move" (row 37); viz `--lib`; mcp; core clippy (all
targets, three features); viz clippy; `rustfmt --check` of each changed file. Name each red against the known lists
(`fix_27_report.md` section 6, `../green_gate_2026-12-23/plan_2026-12-26.md`). No expected value changes without a stop.
Update the folder `CLAUDE.md` and `FEATURE_CATALOG.md` only where they state the old rule.

## Order

Part A first with its gates, then part B. If part A stops, continue with part B and report both.
