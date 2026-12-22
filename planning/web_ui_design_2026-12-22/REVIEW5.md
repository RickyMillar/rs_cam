# Lead review of Toolpaths (rest) and Readiness (2026-12-22)

Accepted when H1 and H2 are fixed: the faults of `REVIEW4.md`, the plus menu, the pick, the planner, Readiness, export.
1575 checks pass on my run (92 s). That time is acceptable. The four red findings are the same as in the present app.
Method: real input at 1920 and 1366 through `checks/lib.mjs`, and a look at 12 pictures.

| # | Fault | Wanted |
|---|---|---|
| H1 | Plus, `Enter`, then `Ctrl Z`: `Uncaught TypeError: Cannot read properties of undefined (reading 'base')`. The panel of 3D Rough then has no cut drawing, no safe cut chart and no feed chart. The view keeps the tapered ball and says `No toolpath yet` | No error. The page is the same as before the add. Do the same test for each act: add, duplicate, delete, move, apply plan, delete setup, each with undo and with the operation selected, then hover, Simulation and Readiness |
| H2 | Hover on a card in the run order turns the cards that it needs on their side. `.up{transform:rotate(90deg)}` in `r3_setup.css` also catches `.it.up`. This was in the version that I accepted before; I repaired `stable/` | Fix the rule. Look for each class name that two files style without a prefix, and make them separate |
| H3 | No check failed for H1 and H2 | After each step of each case, fail on a page error. Add one look check with the pointer on a card. Compare the state and the picture before an act with those after its undo |
| H4 | `Notes 33`. The present app shows 26 for the same job | The same number, or the reason in `NOTES.md` |
| H5 | With 14 operations at 1366, Readiness lists 11 findings, and seven have the same text. The checks go below the fold | One row for each kind of finding, with the numbers of its operations: `Finish cuts 4.27 mm deep: 4, 5, 6, 11, 12, 13`. A click on a number goes there |
| H6 | The hover card stays open behind the right-click menu | The menu closes it |
| H7 | The pick bar shows `Closed shapes` and `Circles` with a line through the text | Not active, with the reason as hover text |
| H8 | An added operation has a toolpath, a stock picture, limits and vendor data that are samples without a label | One `sample data` label in the header of that operation, not many |
