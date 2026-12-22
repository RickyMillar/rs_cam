# Design sketches for the web interface (2026-12-22)

Open `index.html`. Keys C, A, B and 1 to 5 change the sketch and keep the state. These are sketches, not product code.
`r3.html` (key C) is round three. Its part is first, because it is the newest.
`shared.js` holds the state, `view3d.js` the 3D view and the cut diagram, `round2.js` the parts that A and B share.
Common acts: drag a number, or click it and type. Hover a field to mark it in the diagram. `Ctrl Z` goes back.

## C Floating, all charts (round three)

How to use it:
- `Generate All` runs a sample run. `One operation fails` at the top makes operation 3 fail (5 in the larger job).
- Hover a thumbnail for the card. Drag it, or use `Alt` + arrow, to move the operation. `O` turns it off. `V` hides its path.
- Click a chart line, bar, cell or marker to go to its value or its move. The corner icon opens a chart large. `Esc` closes it.
- In Simulation: `Space` plays, the arrow keys step, `[` and `]` change the speed.
- `r3_core.js` holds the run and the dependencies, `r3_charts.js` the charts of an operation, `r3_sim.js` the simulation,
  `r3_ui.js` the panels. `make_data.py` writes `r3_data.js` from `data/` and `reference/`. `make_data.py --check` compares them.

### Keep list

| Item | Where it is now | What changed in form | What is not shown, and why |
|---|---|---|---|
| Heights diagram | Heights tab, and planes in the 3D view | A line and its value row are one object. Drag a line to pin it | Nothing |
| Shape diagram of an operation | Passes, below the cut diagram | Each operation has a cut diagram. Only Face has the pattern diagram | The diagrams of the other operation kinds. The project has four operations |
| Entry, lead-in, dogbone diagrams | Linking | Each diagram opens with its switch | Nothing |
| Safe cut chart, and its bar form | Passes | A line above the axis becomes one text. The large view draws it | The dashed floors for each face. The limits dialog holds their numbers |
| Feed and RPM chart | Passes | The dot moves with the mouse. `Before derate` shows only when a derate exists | Nothing |
| Speed rows and locks | Passes, below the chart | Feed, plunge, spindle, ramp feed and chipload are fields. Spindle policy is in `Recommended values` | About 10 of the 23 recommended values. The reply does not hold them as fields |
| Limits list | Passes: the rows over a limit. `All limits` opens each row | 53 to 170 rows moved one click deeper | The header rows `10 facts used` and `4 to act on` |
| Vendor data | A dialog | The rows that the operation uses come first | The complete table. Six more rows are examples |
| Entry preview | Linking, the entry diagram | One diagram, not two | Nothing |
| Width and depth heat map | Simulation, Metrics | Limits have names. A click on a cell moves the playhead | The percent of time of a cell. `Rigidity DOC` is the 100 % force line. `Min width` is only in Safe cut |
| Four metric cards | Simulation, Metrics | The peak is a text line. The guide (i) is in the large view | Nothing. A limit that is beyond the axis has its line after a break at the right end, and hover gives its value |
| Feed range, width and depth ranges, degraded values | Simulation, Metrics | One line each | The width range of Face: no reply and no picture holds it |
| Limit rows and cut groups | Simulation, one table | Two lists became one table: limits by cut group. Hover gives value, limit and reason | Nothing |
| Warnings, findings | Simulation, Warnings, for one operation. Readiness lists all to act on | Hover gives the full message | Nothing for the four operations |
| Wasted time, hotspots | `Slow places`: list, timeline marks, circles in the view | Two lists became one | 628 of 648 places. The reply holds 20 |
| Now playing, span, item, trace | Simulation, Navigate | Same rows | Trace numbers are sample data |
| Cycle time, moves, distances | Simulation, Project | Same rows | Nothing |
| Timeline | Simulation, at the bottom | **The band is by time. The app band is by move number** | At 1280, the pills with 0 and the speed slider |
| Stock colour and legend | View bar | Deviation is blue, neutral, orange | Opacity of the stock, tool deflection colour, Stock Off or Box |
| Project feed and RPM scatter | Readiness, `Feed rates`, `Open` | The table beside it holds the values and `Apply` | Nothing |
| Pin plan view, flip animation | Setup workspace, Pins and Stock | The two steps are in the panel. The plan has a larger view | Nothing |

Also not in the sketch: Grid, Guides, the Generator steps list, the Moves legend, and the choice of perspective.

### Dependency lines
- A line goes from the source to the operation that reads it. `Stock` lines are low. `Regions` lines are high and have a name.
- Ready is solid. Pending is dashed with a clock. Broken is dashed, red, with a cross. Hover gives source, kind and state.
- Each edge has its own line. The app draws only the worst one of a row.
- Hover marks the chain: a solid bar is what the operation needs, a dashed bar is what it makes out of date.
- A drag shows the lines that break before the drop. In a run, a waiting operation names its source.

### Run states

| State in the strip | Engine today |
|---|---|
| Step n of m, name of the operation, elapsed time | Real: `generation_status`, `plan` |
| Waiting, with its source | Real: `run_state` and its source ids |
| Generating | Real |
| Simulating one operation | **New engine data.** The engine names the setup, not the operation |
| Done, failed with its message | Real |
| No stock, because an operation before it failed | Real: `Blocked` or `Skipped` |
| New picture for one operation | **New engine data**, see below |
| Percent | The engine cannot give it. The page shows none |

- Cancel: finished operations keep their new result. The operation in progress loses its result. The view keeps the old result.
- Failure: the run goes on. Operations that read the failed one get no stock. The others finish.
- An edit stops the run, as today.
- **Conflict with the present app.** A new run releases the old simulated stock at its start, to save memory.
  The operator wants the view to keep it until the run is done. Both stocks are then in memory for a time.
- **Requirement:** the engine gives one stock picture after each operation. Nobody has measured its memory cost.
  Measure it before a decision. A small image from the engine can be cheaper than a stock copy.

### Real, read from a picture, and sample
- Real, from `data/`: limits, marks, peaks, percents, feeds, times, moves, distances, spans, slow places, notes, recommended values.
- Read from a picture, with a label on the page: bars, cells and budget lines of operations 2 to 4. A bar below 3 % is lost.
- From an older picture: `Before derate` (5714 to 4572). The current reply has no derate.
- Sample, with a label on the page: bars and cells of Face, load over time, generation trace.
- Sample, without a label: run times, toolpath lines, tool position, the place of the playhead in the heat map, all of the 14-operation job.
- So the tool does not stand exactly at a slow place. The circle is at the real place.

### Checks
- One command runs all checks: `node checks/run.mjs`. `node checks/run.mjs setup` runs only the cases with this word in the name.
- The checks use real mouse and key input in a hidden Chrome with an empty profile and no network.
- `case_review3.mjs` has a check for each fault of `REVIEW3.md`. `case_review4.mjs` has a check for each fault of `REVIEW4.md`. `case_setup.mjs` has the Setup workspace.
- `case_toolpaths.mjs` has the parts of the Toolpaths workspace of round four.
- `case_looks.mjs` reads contrast, cut text and text over text at 1920x1080 and 1280x720.
  It also looks for a sideways scroll at the widths 1280, 1366, 1500, 1600, 1920 and 2560.
- `case_older.mjs` opens the pages of rounds one and two. `coverage.mjs` compares `COVERAGE.md` with the audit.
- The checks draw the 3D view with few pixels and few path lines, because the processor draws it. `PIXELS=1` gives the full view.
- Not checked: a real GPU, Firefox, WebKitGTK, touch, a screen reader, more than 14 operations, labels over the 3D view.

### Changes after review 3
- `Esc` stops a run-order drag. A gap shows the place. The card stops at the edge of its setup, and one line gives the reason.
- `Show` has four states. A complete run goes one time to the finished part. A click on a thumbnail shows the stock after that operation.
- A sample run takes about 15 s for 4 operations and about 40 s for 14.
- In Simulation the panel follows the playhead. The pin stops this.
- A slow place that is in removed wood or behind the part has another mark. A click moves the section to it.
- After a cancel, the panel says that the toolpath is current and that the stock is not simulated.
- The timeline band has a hover card. A block that is too short for its number is a thin bar.
- The height planes are planes in the 3D view, with the name at the end of the line. No chart label crosses a line.
- The five speed values fit in the panel at each window width from 1280 to 2560, also with their longest numbers.
- Each load card has a line for its limit. A card without a limit has no line.
- **Memory conflict, for the operator.** Recommendation: keep a small picture of the old result, not the old stock.
  Measure it in the engine work.

## C, the Setup workspace (round four, part 1)
`r3_setup.js` and `r3_setup.css` hold it. `COVERAGE.md` gives the place of each surface of the audit areas A02 and A03.

How to use it:
- `Setup` at the top opens it. The strip has the setups, the project, the models and the tools. One panel shows the selected item.
- `Show 14 operations` loads the sample job with two setups, pins, a flip, clamps and a stock change.
- Click a body in the 3D view to select it. A white handle is a drag. `Esc` stops the drag. Each dragged value also has a field.
- Drag a number in a drawing, or click it and type. The arrow keys also change it.
- `Ctrl Z` in Setup goes back one Setup edit. The other workspaces have their own `Ctrl Z`.

### What is different from the present app
- An edit applies at once, and one `Ctrl Z` takes it back. The app has Apply and Cancel for a tool, an obstacle, a stock change and the head.
  Only the pin steps keep a draft with Apply, because they also add drills.
- One drag is one undo step.
- Save to the machine library asks before it replaces a machine. The app does not ask.
- The camera frames the stock again when the setup, the face or the rotation changes.
- An edit makes only the operations that read it out of date, and the operations that start from their stock.

### What has less information than the app
- The material list has no filter field. The browser list goes to a name when you type it.
- Model details: vertices, triangles, polygons and the winding report have no value, because `data/` does not hold them.
- `Not loaded` and `Find the file`: open `river_table` in the project menu, or use `Test states`, `Load warnings`.
- The dust shoe row and the shoe run sheet come with their workspaces.
- Pin drills: the row for an operation that drills with a tool of another size is not built. The job has no pin-drill operation.
- The tool drawing shows the holder only as a block. The head drawing shows the head and the shoe with tool T1.
- Another face or a stock change does not change the toolpaths or the stock pictures in the other workspaces.

### Real and sample
- Real, from `rivmap100.toml` and `data/`: stock, material, tools, machine, kinematics, output, models, paths of the drawing.
- The hardness, densities, force line, frames, pin rules, presets and limits come from the source of `rs_cam_core` and `rs_cam_viz`.
- The keying check is a copy of the rule in `keying.rs`. Hand cases check it. Nobody compared it with the engine on many patterns.
- Sample, with a label: pins, clamps, stock change, load warning, libraries, files to import.
- Sample, without a label: the `$$` text, the new values of a duplicate or of a new tool, the places that `Auto-place` gives. The engine has its own rule.

## C, Readiness and export (round four, part 3)
`r3_out.js` and `r3_out.css` hold it. `COVERAGE.md` gives the place of each surface of the audit area A09.

How to use it:
- The verdict is at the top. Its button is the next step: generate, simulate, show the first finding, then export.
- Each check has a value. A button goes to the cause. The findings come from the same function as in the other workspaces.
- `Export` is at the bottom. On the left, each choice shows its present value. A click shows its fields. The G-code is always on the right.
- `Export G-code` never refuses. If a point is open, it lists the points and asks. The button is red then.
- `Run book`, `Setup sheet` and `SVG preview` open as pages. The ticks of the run book stay in the browser.
- During a run, the run order replaces the export panel, because its pictures show the progress.

### What is different from the present app
- The 7 steps of the wizard are 5 rows on one page. `Preview` is always visible, and `Save` is the button.
- Combined, per setup and per toolpath are one choice in `Files`. The preview shows the chosen file. In the app, it always shows the one-file program.
- An error of the G-code check needs one confirmation in each way of export. In the app, only the wizard stops on it.
- The tool changes are counted in the run order, on one place. In the app, the wizard and Readiness count them in two ways.
- `Export G-code` in the top bar opens Readiness. The top bar has no status text there, because the verdict says the same.

### What has less information than the app
- The page checks 4 rules on the G-code: M6, the feed maximum, a rapid move below the stock top, and an empty program. The app has 10 kinds.
- The G-code shows the first 11 moves of each toolpath, then the number of moves that follow. The app shows the first 200 lines of the whole text.
- No longest cut in the summary, because no value has a source here.
- The run book has no tool profile, no collet and no known/estimated label for each tool value. It has no build number and no date.
- G-code before and after a toolpath, and coolant, are text only: no operation of the sample uses them.

### Real and sample
- Real: the start and the end of the program, the tool change, the pauses and the decimals of the 4 controllers (`crates/rs_cam_core/posts`),
  the head of a file for one setup (`rs_cam_viz/src/io/export.rs`), the warning lines with their ids, the numbers of moves, the times.
- Sample, with a label: the moves in the G-code, and the result of the holder check.
- The page writes no file. A sample toolpath must not reach a machine.

## C, the rest of the Toolpaths workspace (round four, part 2)
`r3_ops.js` and `r3_ops.css` hold it. `COVERAGE.md` gives the place of each surface of the audit areas A04 and A06.

How to use it:
- The plus button in the run order opens the operations. Each one has a small picture of its cut. Arrows, `Enter` and `Esc` work.
- A right click on a picture in the run order opens the acts of that operation. `Del` deletes it. `Ctrl Z` brings it back.
- `Geometry`, `Pick` turns the pick on. A click adds or removes an item. `Shift` adds, `Ctrl` removes, `Ctrl A` takes all.
  `Box` makes the next drag a box. A right click on an item gives the rules. `Tab` goes to the next item under the pointer. `Esc` ends the pick.
- `Recommendation` has `Speeds only` and `Apply all`. `Project feeds` shows all operations and applies in bulk.
- `Plan several finishing tools…` is at the bottom of the plus menu.

### What is different from the present app
- Each act on the list, the selection, the tabs and the plan is one undo step. In the app, some of them have no undo.
- The feeds dialog also has the depth, its suggested value and the width.
- Bulk apply of feeds is one undo step. In the app, it has no undo.
- A pick click toggles an item, and the drag of the camera stays. A box needs the button `Box` first.

### What has less information than the app
- The page has the full fields of four operations: Face, Adaptive 3D, Scallop and Project Curve. Another operation shows the fields,
  the charts and the limits of the nearest one, with the mark `sample data`. It has no recommendation.
- After a change of tool, the charts and the limits stay those of the first tool. A mark says so.
- No list of flat faces, because the terrain has none. No `Island` state, because no closed shape is inside another one.
- The rest regions and the tool map have no picture of each region in the 3D view.
- `Planning cell` and `Split the shallow regions` are fields, but the map does not use them. The map has a cell of 0.4 mm.

### Real and sample
- Real: the 36 curves, their lengths, the part outline. The page calculates the reach, the rest regions and the map of the tools from
  the real relief on a 0.4 mm grid. These are not the numbers of the engine: the engine uses the simulated stock and its own planner.
- Sample, with a label: the circles, the corner, the slot and the lost pick (14 operations only), and the gap of the dust shoe.
- Sample, without a label: the toolpaths and the stock of each added operation. Finishing operations all give the same surface.

## A Docked and B Floating (round two)
- Both: one place for all values, with the section and the speed chart. Diagram and field move together.
- Both: `H` hides the panels. "Show 14 operations" at the top loads a larger job with two setups.
- Strip: hover shows a card, a click selects. Drag or `Alt` + arrow moves an operation. `V` hides its toolpath.
- An operation without a result shows the last known stock, dimmed, in a dashed frame. The card says so.
- The 3D view shows the last result. It changes after Regenerate, as in the real app. The diagrams change at once.
- Sweep in A: the card holds the picture, and the view stays. Sweep in B: the view shows the stock, and the card holds text.
- In B, the new cut of that operation is lighter. The lens comes for cut values. The tool lights for speeds.
- Weak point of A: the 3D view is smaller, and the preview picture is small.
- Weak point of B: the panels cover the edges, and the lens repeats the diagram of the panel.

## Round one
- 1 Refined present: three columns, one bar. Weak point: it does not use the new freedom of the browser.
- 2 Table: operations are rows, fields are columns, with a command line. Weak point: 28 columns need a scroll.
- 3 On the part: the values sit on the part. Weak point: the values are spread, and labels can cover the part.
- 4 Guided: one question at a time. Weak point: more clicks for an expert. The operator rejected it.
- 5 Change line: each change has an author, a before and a now. Weak point: too much UI for the base.
- Sketch 5 still has a prompt field. The operator uses the AI in the terminal, so the app must not have one.

## Contrast (WCAG ratio, calculated)
- A script read each HTML text at 1920x1080 and 1280x720. After the fixes, all text is 4.5:1 or more.
- In A and B, the script does not read text in the drawings or the preview card. Each state has an icon and a word.

## Values from the project
- `rivmap100.toml`: names, tools, stock, material, machine, passes, speeds, heights, linking, boundary.
- `terrain.stl` and `rivers_aligned.dxf`, on a 0.4 mm grid: the 3D shape. `make_assets.py` makes the data files.
- `tp_passes.png` and `readiness.png`: feed 2272 to 2333 mm/min and the finding on Face 5.
- Calculated: chipload = feed / (RPM x 2); stepover from scallop height and R1.0; groove width from the 20° tip.
- The AI reason in D5: 0.2 (`adaptive_woc_factor`) x 6.00 mm = 1.20 mm.

## Sample values and simplifications
- Sample value: the old stepover 1.42 mm, the AI as its author, and all "before" values and authors of the change line.
- Sample value: the states Out of date and Not generated, the generation time, and each simulation result.
- The toolpaths are simple geometry from the sketch, not engine output. The scallop view draws 1 of 3 rings.
- In 1 to 5, the view changes at once when a value changes. The real app must generate first.
- Sample job: the 14 operations, their names, setups, areas, states, and the values 4.00 mm, 0.050 mm and 0.20 mm.
- The preview card shows no time and no distance, because no value for one operation has a source.
- The finding closes when the feed rate is 2333 or more, or feed optimisation is off. The real rule can differ.
- The scallop ridge in the diagram and the ramp in D4 are not to scale. The other cut diagrams are.
- The feed and spindle chart holds arithmetic and the machine range. It shows no cutting limit.

## Round four, REVIEW5 (H1 to H8)

- H3. `lib.mjs` compares the page errors after each step and names the step. `case_undo.mjs` does 14 acts on the run order, plus the delete of a setup. For each one it compares the state, the panel, the charts, the run order, the view bar and the picture before the act and after `Ctrl Z`. The pointer is on a card at that time. Then it goes over the cards, to Simulation and to Readiness. Before the fixes, 97 of the 349 checks failed.
- These checks also found two faults that nobody reported. `Turn off`, the stock source and the rest regions had no undo step. An undo of an add did not go back to the tab before it.
- H1. The hover card held the number of an operation that did not exist after the undo. Now each redraw closes a card without an operation, and the undo closes the pick that the add opened.
- H2. The rule `.up` is now `.su-up`. `.ph` and `.pt` of `r3_ops.css` had the same type of fault. A check reads the css files and fails when two files style one bare class for two purposes.
- H4. The page counted each row of `get_toolpath_diagnostics`. The app counts one note for each id and operation, and leaves out the findings to act on. It also leaves out the five rows of the simulation triage, and it adds `Air cut not measured`. The page now has the same rule and the same number, 26 (`counts.notes` in `project_summary.json`). The triage rows stay in Simulation, Warnings.
- H5. One finding is one kind. The number in `4 to act on` is the number of kinds. The app counts each operation, so a project with many operations has a larger number there. The G-code keeps one warning line for each operation, as in the app.
- H8. The header of an added or duplicated operation has one `sample data` label. The labels in its panel are away, because the header covers them.

## C, the shell and the states (round four, part 4)

`r3_shell.js` and `r3_shell.css` hold this part. Area A01 of the audit gives the words and the rules.

- **Test states** in the black bar has all switches. They are not a part of the design. The old sketches are in the same menu.
- **Project menu**, at the left of the top bar. A dot beside the name shows unsaved changes. A warning mark shows the warnings of the file.
- **Empty project.** Each workspace shows one heading, one line and one button. The button is the same in all four workspaces:
  import a model, set the stock, choose a tool, add a toolpath. The normal page starts with the first toolpath.
- **Unsaved.** The page compares the project with the last save. An undo back to the saved state takes the dot away. The camera, the selection and the results are not a change.
- **Lost connection.** The edits stay in the page and in its address, so a reload keeps them. The notice counts them.
  Look, edit and undo work. Generate, simulation, save, open, import and export wait, and each button says why.
  A run shows its last known step. `Try again` sends the edits.
- **Long run.** The step, the time and `Cancel` are in the strip. The browser tab shows the step. No end time is shown, because the engine gives none.
- **Smaller cells.** The question comes before the run. `Cancel` starts nothing.
- **Redo** is new in the page: `Ctrl Shift Z` or `Ctrl Y`.

### What is different from the present app
- `Test states` and the old sketches took the keys 1 to 5 and A to C. These keys are off now, and 1 to 4 set the view as in the app.
- A project opens from a list of the engine, because a web page cannot open a path on the PC of the engine.
- The refusal shows each old setting in a table with its fix. The app has rows that open.
- A message is at the top right, not at the bottom right: the panels fill the bottom.
- The left button also turns the view. In the app, only the middle or the right button does this.

### What has less information than the app
- No status bar: the counts of toolpaths and moves are in Simulation, `Project`.
- The view bar has no switch for the grid, the guides, the overlays S, P, R and X, or the opacity of the stock.
- No screenshot command, no window size, no present mode.
- The menu shows four recent projects. The app keeps 19.

### Real and sample
- Real: the groups, the names, the ranges and the default values of the preferences (`rs_cam_core/src/settings/mod.rs`), the three old settings and their fixes, the rule for the cell size.
- Sample: the project list, the warnings, the 32 GiB of memory, the size of 0.100 mm, all error messages, the time of a run.
- These preferences have an effect in the page: message times, `Show all toolpaths`, `Stock colour` (at the next open project), `Mouse`. The others only keep their value.
- The page saves in the store of the browser tab. It writes no file.
- The browser does not ask when the tab closes. The final page must do this.

### Faults found in this part
- Chrome refuses more than about 20 address changes in one second. A long drag could then lose the last edits at a reload. The page now saves at most 10 times in one second, and always at the end.
- The cut drawing had the text `Ø6.00` for each tool. It now has the diameter of the tool. The shape in the drawing does not change.
- A first 3D Rough had a broken stock source. It now reads the raw stock.

## Round four, REVIEW6 (J1 to J4)

- **J1.** The top bar and the view bar measure their width against the panel at the right. They take the first form that has room:
  all words, then no project name, then short words. One fixed width decided this before.
  The plus button of the run order and of the setups stays in place when the cards scroll. The cards fade out before it.
  A dependency line no longer takes the click of a setup title. `checks/case_reach.mjs` asks which element is at the middle of each
  visible button, at 33 widths from 1280 to 2560. Two marks of the timeline can cover each other: the panel has a list of them.
- **J2.** The card waited for its turn behind the 14 small pictures. It is now the first in the queue. It shows the last picture of the operation until the new one is ready.
  When the operation has no picture yet, the page draws it before the card opens.
- **J3.** The class name of the cutters was wrong after the renames of REVIEW5, in both projects.
- **J4.** One owner, `S.drag` in `shared.js`, holds each drag that changes a value: heights, dimensions, numbers, chart points, the section handle,
  the playhead, the cards of the run order, the tabs, the pick box and all drags of Setup. The round two pages use it also.
  - The caller names the parts of the state that the drag may change. The owner keeps them at the press.
  - `Esc` or a lost pointer puts them back at once, before the release. No step for Undo stays, and nothing becomes out of date.
  - From the press to the release, the other keys do nothing. Before this rule, `Delete` during a drag deleted the operation.
  - A click on a height line with no move does not pin the height.
  - `checks/case_drag.mjs` tries each kind of drag, and it fails when a file adds a drag of its own.
  - Not under the rule: the camera of the 3D view, the two sliders (playback speed, coarseness), and three drags of the round one pages `d3` and `d5`.
