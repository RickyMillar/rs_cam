# Test guide for the web interface sketch

This is a sketch of the look and the behaviour. No engine is behind it. It writes no file and it cannot harm a project.
You can stop after each task. `Reset` at the top right puts the sketch back to its start.

**What to tell me:** one line for each thing that feels wrong, slow, hard to find or good. The task number is enough, for example: "4: too many numbers".

## Tasks

1. **Read one operation.** Click `3D Rough` in the run order. Look at `Geometry`, `Passes`, `Heights` and `Linking`. Is a chart or a value that you use today missing?
2. **Change a cut.** In `Passes`, change `Depth/pass` to 3. Watch the charts. Press `Ctrl Z`.
3. **Drag a height.** In `Heights`, drag the `Retract` line up. Press `Esc` before you release, then drag again and release.
4. **Run the job.** Click `Generate All`. Watch the thumbnails. The view keeps the old result, then shows the finished part. This takes about 15 seconds.
5. **Read the simulation.** Open `Simulation`. Press `Space` to play. In `Warnings`, click a slow place. In `Metrics`, make one load card large.
6. **Read a large job.** Click `Test states`, then `14 operations`. Hover on the cards. Do the lines between the cards tell you which operation needs which?
7. **Set up the stock.** Open `Setup`. Click `Left clamp`, then drag it by its white handle. Click `Setup 2`. Click `Pins`. Click a tool.
8. **Choose what to cut.** Click `Test states`, then `4 operations`. Open `Toolpaths`, select `Project Curve`, open `Geometry`, then click `Pick`. All rivers are selected at the start. Click a river to remove it, and click it again to add it. Click `Done`.
9. **Add an operation.** Click the plus button at the end of the run order. Are the small pictures clear? Choose one. Press `Ctrl Z`.
10. **Export.** Open `Readiness`. Read the findings. Click `Run book`. Then click `Export G-code`. Is the question correct for a job with findings?
11. **Start from nothing.** Click `Test states`, then `Empty project`. Follow the yellow button until the G-code shows.
12. **Lose the engine.** Click `Test states`, then `4 operations`. Then switch on `No connection`. Change a feed rate. Click `Try again`.

## Questions: answered

You said yes to all four recommendations on 2026-12-23. They are D10 to D13 in `web_ui_audit_2026-12-22/DECISIONS.md`.

| Question | Recommendation |
|---|---|
| A run needs memory for the old and the new stock, if the old result stays on the screen. What do we keep? | Only a picture of the old result. We measure the memory in the engine work |
| Setup edits apply at once, and `Ctrl Z` takes them back. The present app has `Apply` and `Cancel` | Keep it. Only the pins keep `Apply`, because they also add drills |
| The timeline shows the job by time. The present app shows it by number of moves | Keep it by time. You see where the hours go |
| Readiness counts one finding for each kind. The present app counts one for each operation | Keep it by kind. With 14 operations the list is 4 rows and not 11 |

## What is real

- Real, from `rivmap100`: the 4 operations, their values, limits, vendor data, findings, times, tools, stock and machine.
- Shape from a picture: the load charts in `Simulation`. The page says so.
- Sample data, with a label: the job with 14 operations, clamps, pins, the libraries, the G-code moves, the holder check and each operation that you add.

## Known limits

- Only 4 of the 25 kinds of operation have their full fields. The others show the fields of the nearest kind.
- Not in the sketch yet: the switches for the grid, the guides and the stock opacity, the region map, the collision marks, the perspective view and the screenshot command.
- Most preferences keep their value but do nothing.
- The browser does not ask when you close the tab with unsaved changes. The final page must ask.
- I tested it only in Chrome, without a real graphics card. Your PC must draw the 3D view faster than mine did in the test.
