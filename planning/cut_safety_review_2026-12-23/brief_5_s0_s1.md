# Brief: repair 5, stages S0 and S1 (a 3D Rough takes one pass per layer)

Status: ready, after the commit of 3g. The design is `design_one_pass.md`; its lead rulings at the end bind you.
S0 is a red sentry with no change in `src/`. S1 is one small change in `adaptive3d/path.rs`. The lead reviews S0 before
S1 starts.

## Base

The design was written at `68ec27cac`. Repairs 1 to 6e, 4b and 3g came after it, and repair 4 changed the descent below the
stock bottom. So first repeat the main numbers of the design on HEAD, with the short copy (`lead/cut/lead/w/base.toml`):

- the deepest cut of the back rough at Depth/Pass 4.125 (design: 7.50 mm), the length over 4.7 mm (717 mm) and the wide length
  (47 mm), and the time of the toolpath (the speed gate says 1879 s now, the design 1795 s with an older clock);
- the same for 3.4 (design: 4.60 mm, 0, 0). The time of 3.4 on HEAD is the new limit of stop rule 3.

A number that differs from the design is a finding: send it to the lead before S0.

## S0: the sentry

Section 4 of the design: the measure, the cases, the two asserts. In addition:

- The measure reads the EMITTED path of the default dressups, and not only the planner path.
- Each case prints one line: strategy, deepest cut, wide length over the limit, wood that stands at the end.
- Red cases are `#[ignore]`-free but expected red: put the table of the expected results on HEAD in one place, so that a stage
  turns a row from red to green. A row that turns green with no change of the table must fail the test, and so must a row that
  turns red. The table names the stage (S1 to S5) that must turn the row.
- The controls are green on HEAD.
- The test takes less than 60 s in the test profile. Run the cases at the same time.

## S1: the replay record

Section 2.2 of the design. One `begin_toolpath` and one `end_toolpath`. Also:

- Lead ruling 3: the rapid through stock at Depth/Pass 3.2 and 3.3 with the helix entry, before and after.
- G2-A and G1-A of `planning/green_gate_2026-12-23/triage.md`: which red rows turn green (`planner_sim_dexel_parity_*`, `_p43`,
  `_p44`). No expected value changes.
- Memory and time of the planner, before and after, on the back rough, the front rough and rivmap100 (stop rule 2).
- The speed gate and the board programs. Each 3D Rough program can change: give the seconds, the deepest cut and the wood that
  stands, before and after.

## Speed condition of the operator

"the fixes shouldnt really slow down any cut. only if its useful cutting." S1 can add cuts, because the planner then sees wood
that it lost. State for each program: seconds more, and the volume of wood that those seconds cut. Time with no wood is a finding.

## Rules

As in `brief_6a_header.md`. Stop rules 1, 2 and 5 of the design apply. Report file `fix_5_s0_s1_report.md`.
