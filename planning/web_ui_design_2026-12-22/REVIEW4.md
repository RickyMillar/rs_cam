# Lead review of the Setup workspace and the fixes (2026-12-22)

Accepted: the Setup workspace, F1 to F8 and F10. All 755 checks pass on my run also (91 s, on a busy PC).
Method: real mouse and key input at 1920, 1500 and 1366, and a look at 14 pictures.

## Decisions

- A Setup edit applies at once and `Ctrl Z` takes it back. Accepted. The pins keep their draft with Apply.
- The missing information in the report is accepted, except the material filter: type-to-find in the list is enough.

## Faults

| # | Fault | Wanted |
|---|---|---|
| F11 | Fixed after this review started. I verified 16 states at 1280, 1366, 1500 and 1920: no cut field, no sideways scroll | Closed |
| F12 | Fixed at the same time | Closed after a look at the picture |
| G1 | A wrong value changes the project without a word. Stock X: `-5` becomes 1.00 mm. `abc` and `0` leave 1.00 mm | The field keeps the last good value and one line says why, for example `Size must be more than 0`. Do this for each number field in each workspace. Never put a limit value in place of the typed value |
| G2 | After an undo of the face, the message is `Undone: setups.1.face.` | A name that a person knows: `Undone: face up of Setup 2`. A check that no message shows an internal path |
| G3 | The verdict of an operation is different in different places. After a run: the top says `Face 5 runs above its feed rate`; the timeline shows a green mark on Face 5; Scallop Finish is `over limit` in the timeline, but `Current` in the run order | One function gives the findings of an operation. The top chip, the thumbnail, the timeline band, the counts and Readiness all read it. "Current" (is it up to date) and "has a finding" (is it good) are two facts |
| G4 | The setup cards show a warning triangle beside `Top face up`. The triangle is about out-of-date operations | The mark stands with its own words. The face text has no mark |
| G5 | A setup with `Front` up changes the project row `Stock` from 140 x 140 x 25 to 140 x 25 x 140 | The project row always shows the project size. The size as it lies belongs to the setup |
| G6 | With `Front` up, the work zero stays on `Alignment Pins`, but the pins do not exist for this face. Only a small line in the view says so | A finding on the setup, beside the work zero field, with a button to another zero |
| G7 | `Finished part` shows no toolpaths, but `Selected` stays lit | The control shows the truth: draw the paths, or show the control as not active |
| G8 | `100 % force budget` touches its line in the simulation chart. `Rigidity DOC` touches its line at 1500 px | The cross check of F9 also covers the simulation charts and 1500 px |
| G9 | `Top face up` is partly under the view bar at 1920 | The label stays clear of the panels |
| G10 | A hover text stays on the screen after a key press and covers a heading | A key press or a click removes it |
