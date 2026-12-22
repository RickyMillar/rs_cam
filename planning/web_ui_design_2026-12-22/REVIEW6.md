# Lead review of the shell and the states (2026-12-22)

Accepted when J1 to J4 are fixed: the shell, the states, the faults of `REVIEW5.md`. 2515 checks pass on my run (156 s, on a busy PC).
Method: real input at 1920x1080 and 1600x900. I went from an empty project to the G-code, lost the connection with an edit, and did each task of `TEST_GUIDE.md`.

| # | Fault | Wanted |
|---|---|---|
| J1 | From about 1501 to 1650 px wide, the top bar goes under the right panel, and `Generate All` is hidden. A click on its place opens the name field of the operation. At 1536 px, `Hide panels` is hidden also, and `Add setup` with 14 operations in Setup | Each button is free at each width from 1280 to 2560. A check asks `document.elementFromPoint` at the middle of each visible button, in each workspace, with 4 and 14 operations, with and without unsaved changes, with a long project name, during a run and with no connection. Use steps of about 40 px, not only the usual sizes |
| J2 | The hover card of operation 6 of 14 has an empty grey picture for about one second when the PC is slow | Never an empty picture: show the thumbnail, larger, until the sharp picture is ready |
| J3 | In the plus menu of a new project, the cutters are black on a dark background (Face, Chamfer, Parallel, V-carve). In `rivmap100` they are light | Light in both |
| J4 | `Heights`: `Esc` during the drag of the `Retract` line does not cancel. 19.00 became 21.90, and it stayed 21.90 after `Esc` and the release | `Esc` puts the start value back for every drag in the sketch: height lines, dimensions in the cut drawing, numbers, points in the charts, the section handle and the playhead. One rule in one place, and a check that tries each kind of drag |

Accepted as they are: the count of findings by kind, the six `later` rows, the sample fields of the other operation kinds, the preferences that only keep their value.
