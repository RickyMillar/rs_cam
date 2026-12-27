# Brief: warnings stage S4, two findings at generation (rows 16d, 6f)

Contract: `design_21_missing_warnings.md`, section 2 "S4", section 3 (row S4), section 4 "S4" (five injections), section 5, and
the lead rulings (ruling 4: row 6f names the hole only). S1 (`a7cedc39c`) and S2 (`dc0fd6640`) are done. Find each site by its
name; line numbers can have moved. The machine rules, the known reds and the report form are those of `brief_warn_s1.md`.

- **16d:** a Bore with a bit that does not cut at its centre, in a hole that leaves a post under the core, says so also with no
  simulation. With a fresh simulation the operator sees one message, not two.
- **6f:** a Bore hole that the boundary cuts in part is named, one line per op.

## Proof

- Two sentries, red first, and the five injections on the final code. Restore each file, prove it with `cmp`.
- An independent count for 16d: replay the emitted path of the 20 mm hole with the recessed core and state the height of the
  post. A hole with no post must be silent, a hole with a post must not.
- The 22 gate programs against `g_ws2`: equal, or only comment lines differ. Name each new line.
- Scratch `lead/cut/w4/`, report `fix_warn_s4_report.md`. Bless nothing, commit nothing.
