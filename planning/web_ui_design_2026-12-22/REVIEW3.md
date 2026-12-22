# Lead review of round three (2026-12-22)

Accepted: the look, the charts, the heights tab, the dependency lines, the run states, the honest notes.
I used the page with real mouse and key input (`checks/lead_driver.mjs`) and looked at each picture.

## Faults to fix

| # | Fault | Wanted |
|---|---|---|
| F1 | `Esc` during a drag in the run order does not cancel. My drop landed at number 8, but I held the card between 1 and 2 | `Esc` cancels. During the drag, a gap shows the exact place of the drop. If the operation must stay in its setup, the card and the gap stop at the edge of that setup and one line says why |
| F2 | After a run, the view shows the stock after the selected operation. The operator wants "the full sim when done" | `Show` gets four states: finished part, after this operation, stock before, model. A complete run changes the view one time, to the finished part. A click on a thumbnail shows the stock after that operation |
| F3 | The sample run of 4 operations ends in about 3 to 5 s. Nobody can read the progress | About 15 s for 4 operations and 40 s for 14. The real run took 33 s for 4 |
| F4 | The Simulation panel shows 3D Rough when the playhead is at the end of the job with the V-bit | The panel follows the playhead. If a person pins an operation, the panel says so |
| F5 | Slow places in the wood that the section removed float in the air beside the part. Places behind the section show through it | Hide them or draw them faint. When a person goes to a place, the section moves so that the place is visible |
| F6 | After a cancel, an operation that has a toolpath but no simulated stock says `Current` with a dark picture | Two facts, two words: the toolpath is current, the stock is not simulated |
| F7 | The Simulation workspace loses the thumbnails, which the operator likes most | Hover on an operation in the timeline band shows the same card with the picture |
| F8 | The height names in the 3D view are hard to connect to their lines, because the lines cross the white section | Draw the planes so that they read as planes, and put each name at the end of its line |
| F9 | The text `Recommended` and `Before derate` touch the dashed line in the feed chart. `Max RPM` meets the dashed line for Scallop | No label crosses a line |
| F11 | In a window of 1500x1300, the speed fields are cut at the right and the panel has a sideways scroll | No sideways scroll at any width from 1280 to 2560. Check 1366, 1500, 1600, 1920 and 2560 |
| F12 | A limit above the axis shows only as text on the four load cards | Add a small limit mark at the right end of the axis, as the present app does, so that each card has the same visual cue |
| F10 | The check scripts are not in the project | Put them in `checks/` with one command that runs all of them. Split them so that they run in parallel, about one minute in total |

## Decisions

- The timeline band stays by time. It is a better picture of the job than the band by move number.
- The section and the hover card stay as they are.
- The conflict on the memory of two stocks goes to the operator with a recommendation: keep a small picture of the old
  result, not the old stock. Measure it in the engine work.
