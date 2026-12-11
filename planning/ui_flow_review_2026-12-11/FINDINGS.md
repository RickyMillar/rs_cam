# rs_cam GUI: user flow review, 2026-12-11

Build under review: the release `rs_cam_gui` of commit `230d298aa`.
Method: I did seven jobs in the GUI through its MCP tools and judged each
step from a `screenshot_gui` image. This review changes no code.

## How to read this file

- Part 1 ranks the ten findings that cost a daily user the most time.
- Part 2 lists what the review did not see.
- Part 3 holds each finding: what I observed, with the screenshot.
- Part 4 holds the proposals. Part 3 holds no proposals.

Severity words:

- **Critical**: the screen can let a damaged part or tool go to the machine.
- **High**: the operator loses minutes, or can make a wrong decision.
- **Medium**: the operator hesitates, looks again, or does one more step.
- **Low**: the screen is not tidy, and the cost is small.

Frequency words: **every session**, **sometimes**, **rarely**.

## Part 1. The ten findings that cost a daily user the most time

| Rank | Finding | Cost in one line | Frequency | Severity |
|---|---|---|---|---|
| 1 | F01 | A project file keeps no result. Each open needs a full generation and simulation. | every session | High |
| 2 | F02 | One edit empties the Simulation workspace. No old result stays for reference. | every session | High |
| 3 | F03 | Each simulation run opens at 0:00 and shows an uncut block. | every session | High |
| 4 | F04 | The same state has different counts on different surfaces. The operator reads each number two times. | every session | High |
| 5 | F05 | The Warnings tab cuts each line short and puts 20 advisory lines after 3 warnings. | every session | High |
| 6 | F06 | Readiness says NOT READY but does not name the cause or go to it. | every session | High |
| 7 | F07 | A blocked operation shows "Not ready" and a red outline, but no reason text. | sometimes | High |
| 8 | F08 | The export button opens a wizard of seven steps. | every session | Medium |
| 9 | F09 | The Passes tab puts two charts first. The fields that change daily are below them. | every session | Medium |
| 10 | F10 | Holder clearance is "Not checked" after each run. The operator must push a button each time. | every session | Medium |

The most severe finding is not in this table, because it does not occur
daily: **F11** (Critical). An operation that cuts 5 mm into the model shows
"all clear" in the Simulation workspace, and Readiness does not list it.

## Part 2. Limits of this review

- **Update, same day:** the new MCP tool `ui_input` removed the two limits
  below. `IA_FINDINGS.md` in this folder holds the second pass: menus,
  drop-down lists, drawers, the setup, tool, stock and machine panels,
  Preferences, All viewport options and the export wizard steps.
- (First pass) The MCP tools cannot click. I did not open a menu, a
  drop-down list, a tooltip or a closed drawer.
- I did not see these surfaces: the setup properties panel (orientation,
  datum), the tool properties panel, steps 2 to 7 of the export wizard,
  step 2 of the pin wizard, Preferences, All viewport options.
- Where a finding uses the source instead of a screenshot, the finding says
  so. I read the source for the menu items and for one closed drawer.
- A toast that starts with "MCP:" comes from the test method. The position
  of the toast is a GUI property.
- I made no comparison with a different CAM program. I had no source to cite.
- Job 5 used a dome model with a second setup, not a real two-sided part.
- All sizes are from a 1920 x 1165 window.

State of the GUI at the end: `rivmap100_tiered_finish.toml` is loaded again,
generated and simulated at 0.2 mm. The camera and one stock colour overlay
are not in their start state. I saved nothing in `planning/fixtures/`.

## Part 3. Findings (observations only)

### Project state and results

#### F01. A project file keeps no result

- Job and step: job 6 (return after a break); job 2, step 1 (open).
- What I did: I saved the dome project after a full generation and
  simulation. I loaded it again. I also loaded `rivmap100_tiered_finish`.
- What I expected: the toolpaths and the last simulation, or a line that
  says they are gone.
- What happened: each operation of the dome project had a grey dot and no
  path. The rivmap project started one generation by itself ("Auto-regenerating
  1 toolpath(s)") and left three operations at "Pending". The dome project
  started none. No text gives the rule.
- More observations from the same step:
  - No surface in the window content shows the project name or the save
    time. (The capture has no OS title bar.)
  - After a load and a Generate All, with no edit, the status bar shows
    "Modified".
  - From the source (`ui/menu_bar.rs`): the File menu has "Open Job" and
    "Save Job". It has no New, no Save As and no recent files list.
- Screenshots: `j6_01_reopened_small.png`, `j6_02_rivmap_opened.png`,
  `j6_03_generating.png`.
- Frequency: every session. Severity: High.

#### F02. One edit empties the Simulation workspace

- Job and step: job 2, after the edit.
- What I did: I changed Depth/pass of one operation from 3.0 to 2.5 mm and
  opened the Simulation workspace.
- What I expected: the old result, marked as out of date.
- What happened: the viewport was black. It showed no stock, no model and no
  grid. The left panel said "Ready to simulate". It did not say that one
  operation was out of date. The dock said "Target: none — select an
  operation", but an operation was selected.
- These actions also removed the simulation: add a toolpath, add an empty
  setup, set the face of the empty setup.
- After the new run, no surface compares the two results (5:04 became 5:39).
- Screenshots: `j2_03_sim_stale.png`, `j2_04_sim_after_regen.png`.
- Frequency: every session. Severity: High.

#### F03. Each simulation run opens at 0:00

- Job and step: job 1, check the result; again in jobs 2, 4 and 5.
- What I did: I opened the Simulation workspace after Generate All.
- What I expected: the finished part.
- What happened: the playhead was at 0:00. The viewport showed the uncut
  block. The operator must jump to the end after each run.
- Screenshots: `j1_11_simulation.png`, `j2_04_sim_after_regen.png`.
- Frequency: every session. Severity: High.

#### F12. The stale marks are small and the status bar count is wrong

- Job and step: job 2, find what is stale.
- What I did: I edited one operation and looked for the stale state.
- What happened:
  - The row mark is a dot of about 6 px. Orange is "out of date", green is
    "done", grey is "no result". No text or legend gives the meaning.
  - Each row also has a colour bar for the toolpath identity. "Pocket 3" had
    an orange bar. Orange then has two meanings in one list.
  - The workspace tabs get an orange or red dot. The meaning is not shown.
  - The status bar said "Toolpaths 2/2" with one operation out of date, and
    "Toolpaths 4/6" with three of four out of date. At the same time
    Readiness said "1/3 current". The two counts use different rules.
  - The inspector is clear: "Out of date · old: 1870 moves · Regenerate".
  - On a rest operation, the edited operation itself showed "Waiting", not
    "Out of date". The reason is behind a small "ⓘ 3" count.
- Screenshots: `j2_01_after_edit_stale.png`, `j2_02_stale_op_heights.png`,
  `j2_05_rivmap_chain_stale.png`, `j3_01_wrong_tool.png`.
- Frequency: every session. Severity: Medium.

#### F13. "Stale" also means "not complete"

- Job and step: job 3, after a Generate All with one blocked operation.
- What happened: the simulation had run seconds before. The workspace said
  "Results are stale. Regenerate Scallop Finish 2 first" in four places: the
  button, a card, the inspector header and a bar above the timeline. The
  operation could not generate, because its tool was the wrong type. The
  message did not say that. The two blocked operations had no row in the
  simulation list.
- Screenshot: `j3_02_sim_collisions.png`.
- Frequency: sometimes. Severity: Medium.

### Feedback on faults and limits

#### F11. A cut into the model shows "all clear" in Simulation and is absent from Readiness

- Job and step: job 5, the Face operation of the bottom setup.
- What I did: I added a Face operation to a bottom setup with its defaults
  and ran Generate All.
- What I expected: each surface that gives a verdict shows the fault.
- What happened:
  - The Toolpaths inspector showed a red banner: "Cuts into the model". This
    banner is clear.
  - The operation status was "Done · Part". The word "Part" has no
    explanation.
  - The Simulation list row of the same operation said "✓ all clear".
  - The Warnings tab did not list the fault.
  - Readiness did not list the fault. Its verdict was NOT READY for a
    different cause.
  - `get_toolpath_diagnostics` reports it as `safety.cuts_into_model`,
    severity "severe": 800 of 986 sampled positions, 5 mm deep.
  - The reply of `generate_all` had no error and no warning.
- Screenshots: `j5_03_toolpaths_two_setups.png`, `j5_04_sim_two_setups.png`,
  `j5_05_readiness_two_setups.png`.
- Frequency: sometimes. Severity: Critical.

#### F07. A blocked operation does not say why

- Job and step: job 1, first operation; job 3, wrong tool.
- What I did: (a) I added a tool with a name and a diameter only, then a 3D
  Adaptive operation. (b) I gave a flat end mill to a Scallop Finish.
- What I expected: one line of text with the cause and the place to fix it.
- What happened:
  - (a) The inspector showed "Not ready", a red outline on the Tool field
    and "ⓘ 3". The cause was "state centre cutting for tool T1". It was not
    on the screen. Readiness said only "Operations: 0/1 current".
  - (b) The inspector showed "Not ready", a red outline and "Feeds
    unavailable". The cause was "Scallop Finish requires a Ball Nose or
    Tapered Ball Nose tool". It was not on the screen. The old path of 1964
    moves stayed in the viewport and in the status line.
  - A second message of case (b) tells the operator to use "the Feeds tab".
    The inspector has no Feeds tab. The speeds are in Passes.
  - Good pattern in the same area: an empty Pocket shows red dots on the
    Geometry and Heights tabs, "Select faces or loops" and "Floor Not set".
- Screenshots: `j1_07_adaptive_added.png`, `j1_08_readiness_blocked.png`,
  `j3_01_wrong_tool.png`, `j3_04_pocket_empty.png`.
- Frequency: sometimes (each new tool, each wrong pairing). Severity: High.

#### F06. Readiness gives a verdict without a cause or a path to it

- Job and step: job 1, before export; jobs 3 and 5.
- What happened:
  - The headline said "NOT READY — resolve issues first". No line said
    which rows caused it.
  - The Tool load rows read "body · depth 370 % over vendor depth cap…" and
    "link · chip min 40 % under floor". The first is cut short with 300 px
    of free width beside it. The words "body" and "link" have no
    explanation.
  - No row goes to the operation or the field that it names.
  - The page uses one third of the window width and has no viewport.
  - With faults: "1/3 current — 1 edited since generation" did not name the
    two blocked operations. "2 not in the run sheet" gave no names.
  - "✓ Feeds: 3 toolpaths at or above recommendation" was green while one
    operation had no feeds.
  - The headline order is not logical. A project with no generation and no
    simulation got the amber "REVIEW BEFORE CUTTING". A fully generated and
    simulated project got the red "NOT READY".
- Screenshots: `j1_08_readiness_blocked.png`, `j1_14_readiness_done.png`,
  `j3_03_readiness_faults.png`, `j6_02_rivmap_opened.png`.
- Frequency: every session. Severity: High.

#### F04. Counts for one state do not agree between surfaces

- Job and step: job 1, check the result; job 3.
- What happened on one project state (dome, two operations):

| Surface | Text |
|---|---|
| Simulation, inspector header | "3 to act on" |
| Simulation, Cut metrics of Scallop | "6 outside limit", with a green tick on each card above it |
| Simulation, play bar | "✓ load 1/2", "✗ exceeds 1/2" |
| Simulation, Warnings tab | "✓ within 1/2", "✗ exceeding 1/2", "Must address: Annotation 105" |
| Readiness | two rows "exceeds", one row "advisory" |
| `export_gcode` reply | "Export warnings (5)" |

- Collisions: the status bar said "Collisions 57" in grey text. Simulation
  said "57 safety". Readiness said "Rapid collisions: 1 toolpath".
- The operation number is 1-based in the dock ("Target: #1 3D Adaptive 1")
  and 0-based in the warnings ("TP0 '3D Adaptive 1'").
- Screenshots: `j1_12_sim_end.png`, `j1_13_sim_warnings.png`,
  `j1_14_readiness_done.png`, `j3_02_sim_collisions.png`,
  `j3_03_readiness_faults.png`.
- Frequency: every session. Severity: High.

#### F14. Readiness and Simulation say "within"; the export warns about the same operation

- Job and step: job 1, export.
- What happened: for 3D Adaptive 1, Readiness showed four green "within"
  rows and Simulation showed "Cut metrics — within limits". The
  `export_gcode` reply said: "the simulation measured 11025 of 13794 cutting
  samples outside the safe envelope; the worst crosses the machine rigidity
  by 28 %".
- Screenshots: `j1_11_simulation.png`, `j1_14_readiness_done.png`.
- Frequency: every session with a cut past the envelope. Severity: High.

#### F05. The Warnings tab is hard to read

- Job and step: job 1, check the result; job 3, collision.
- What happened:
  - Each line is cut at the panel width with "…". The cut removes the part
    that makes the line different from the next line.
  - Three warnings came first. Twenty lines "9.2s wasted around (28.0, -1.5,
    0.5) — engagement…" came after them, then "+83 more advisories (the cap
    withheld them)".
  - With a low retract plane, the tab listed 57 lines with the same visible
    text: "Rapid passes through uncut stock on TP0 '3D Adap…".
  - The cause was one setting: Retract 11 mm below Top height 20 mm. A
    static check found it at the edit. No collision line names that check.
  - The inspector header sentence is 40 words long: "crosses material an
    upstream op left standing: 5.1% of cutting samples remove more than
    0.94 mm (3x this pass's own 0.31 mm median bite), peaking at 1.55 mm".
  - With "59" on the Warnings tab, the four tab labels became smaller.
- Screenshots: `j1_13_sim_warnings.png`, `j3_02_sim_collisions.png`.
- Frequency: every session. Severity: High.

#### F15. Air cut has three values and one "degraded" label on one screen

- Job and step: job 1, check the result.
- What happened: the header said "High air cutting (42% of total runtime)".
  The warning line said "43% air-cut". The Informational block said "Air cut
  29% (+13% skin)". The Metrics tab said "Air-cut % — degraded at 0.50 mm
  cell". Radial engagement and Chip engagement had the same label. The
  program selected the 0.5 mm cell itself (auto).
- Screenshots: `j1_12_sim_end.png`, `j1_13_sim_warnings.png`.
- Frequency: every session. Severity: Medium.

#### F16. A new job with the program defaults ends at NOT READY

- Job and step: job 1, all steps with defaults.
- What happened:
  - A new 3D Adaptive got Depth/pass 3.0 mm in a yellow field. The program
    warned at once: "Cut 3.00 x 1.50 mm is outside the safe envelope".
  - Its feed was 3999 mm/min, 1 below the travel rate of the default
    machine. A line below said "first slot · chip max 15 % over limit".
  - A new Scallop Finish got "depth 370 % over vendor depth cap" and "chip
    min 40 % under floor" after simulation.
  - A new Face on the bottom setup got depth 5.0 mm and cut into the model
    (F11). A new Parallel finish got stepover 0.15 mm and a "very fine
    stepover" note.
  - The simulated part had gaps through the stock floor around the dome. No
    surface gave a reason.
- Screenshots: `j1_09_passes_tab.png`, `j1_12_sim_end.png`,
  `j1_14_readiness_done.png`.
- Frequency: every new operation. Severity: High.

#### F10. Holder clearance needs a manual check after each run

- Job and step: job 1, before export.
- What happened: Readiness said "Holder clearance: Not checked" after each
  Generate All. The primary button of the page was "Re-check holder
  clearance", also when no check had run. In a different state the same
  button position held "Review toolpaths".
- Screenshot: `j1_14_readiness_done.png`.
- Frequency: every session. Severity: Medium.

#### F17. Cycle time has a yellow caution on each surface until the machine has kinematics

- Job and step: job 1, simulation and Readiness.
- What happened: the play bar said "5:04 (no accel: no machine kinematics)".
  Readiness used four lines for the same statement. The default machine
  "Generic Wood Router" has no kinematics. In the Project tab the same text
  was cut short: "15:11 (no accel: no machine k…".
- Screenshots: `j1_11_simulation.png`, `j1_14_readiness_done.png`,
  `j4_01_sim_project_tab.png`.
- Frequency: every session until the operator sets a machine. Severity: Low.

### Flow

#### F08. The export button opens a wizard of seven steps

- Job and step: job 1, export.
- What happened: "Export G-code…" opened "Export Wizard" at step 1 of 7:
  Post, Output layout, Coordinate & units, Tool change & spindle, Setup
  pauses, Preview & validate, Save. Step 1 showed fixed facts of the post
  and one drop-down list. The line "No PostLimits set — values pass through
  unclamped" uses an internal name.
- From the source: the File menu has "Direct export (skip wizard)" as a
  sub-menu. The Readiness page does not show it.
- I did not see steps 2 to 7.
- Screenshot: `j1_15_export_wizard.png`.
- Frequency: every session. Severity: Medium.

#### F18. No surface compares two ways to cut one feature

- Job and step: job 4.
- What I did: I added a Parallel finish beside the Scallop Finish on the
  same dome, generated and simulated.
- What happened:
  - The second finish ran after the first and cut almost no material. Its
    metrics did not describe the alternative.
  - The Project tab gave totals only: cycle time, moves, operations, cut
    distance, rapid distance. No surface gave the time of one operation as a
    number. The timeline showed the proportion as bar lengths.
  - To compare, the operator must disable one operation, run Generate All,
    open Simulation, jump to the end, read and write down the numbers, then
    do the same for the other operation. That is about 12 actions and a
    paper note.
  - One compare control exists: "Fresh stock — Not compared — Compare" on a
    rest operation. It compares a different thing.
- Screenshots: `j4_01_sim_project_tab.png`, `j6_03_generating.png`.
- Frequency: sometimes. Severity: Medium.

#### F19. The deviation colours have no scale on the screen

- Job and step: job 4, judge the finish.
- What happened: "Stock colour: Deviation" coloured the part blue, green and
  red. The legend was a closed chip "Stock deviation ▾". No number and no
  sign (too much or too little material) was visible.
- Screenshot: `j4_02_deviation_navigate.png`.
- Frequency: sometimes. Severity: Medium.

#### F20. The camera does not frame the work

- Job and step: job 1, import; job 6, open.
- What happened:
  - After an import the camera stayed at its start pose (distance 200 mm,
    target 0,0,0).
  - After a load, and after Reset View, the camera went to distance 72 mm
    for a 40 mm model. The dock and the timeline hid the lower part of the
    model. The stock box was outside the view.
- Screenshots: `j6_01_reopened_small.png`, `j4_01_sim_project_tab.png`.
- Frequency: every session. Severity: Medium.

#### F21. Two-setup job: the flip is not in the run sheet

- Job and step: job 5.
- What happened:
  - Good: the Toolpaths list groups operations below each setup name. The
    viewport turns the part for the selected setup and draws the flip axis.
  - The run sheet listed "3. Bottom side · 6mm flat" as one more row. It had
    no flip instruction and no zero position.
  - The pin wizard is named "Pin setup", its button is "Set up pins…", its
    panel section is "Alignment pins" and its first step is "Dowels".
  - The wizard preview drew the 50 x 50 mm stock as a wide rectangle with no
    view name. The heading "Drills" had nothing below it.
  - "Flip: Bottom side, about y = 25.0 mm" does not name the frame. The
    stock spans y = -5 to 45 mm in the Stock panel.
  - The Stock panel has "Origin". The setup has a datum. I did not see the
    setup panel, so I did not see how the two relate on screen.
  - `list_setups` returns no datum and no rotation.
- Screenshots: `j5_01_two_setups.png`, `j5_02_pin_wizard.png`,
  `j5_05_readiness_two_setups.png`.
- Frequency: sometimes. Severity: Medium.

#### F22. The first screen and the guide

- Job and step: job 1, first minute.
- What happened:
  - The program opened in the Toolpaths workspace. Step 1 of the guide is
    "Import a model", which belongs to Setup.
  - "Generate All" was the largest control and was active with no toolpath.
  - The guide is in the right panel only while nothing is selected. An
    import selects the model, so the guide went away after step 1.
  - The buttons that add a setup or a toolpath are a bare "+". The tool row
    has "…" where the other rows have ">".
- Screenshots: `j1_01_empty_start.png`, `j1_02_after_import.png`,
  `j1_03_setup_ws.png`.
- Frequency: rarely for a daily user. Severity: Low.

#### F23. Modes and overlays that start by themselves

- Job and step: jobs 2, 3 and 5.
- What happened:
  - A selected Scallop Finish coloured the model by "Reach" (green with a
    red band) with no operator action. The legend said "≤ 9.0 %
    unreachable !".
  - A selected Pocket or Face put the viewport into "Picking ▸ Selection"
    mode with a filter bar, also when the operator only looked at the
    operation.
- Screenshots: `j2_01_after_edit_stale.png`,
  `j5_03_toolpaths_two_setups.png`.
- Frequency: sometimes. Severity: Low.

### Information architecture

#### F09. The Passes tab puts the daily fields below two charts

- Job and step: job 2, change a depth or a stepover.
- What happened:
  - The tab starts with "SAFE CUT": two charts, about 370 px high.
    Stepover is at y = 690 and Depth/pass at y = 720 of 1165.
  - On a rest roughing operation the SPEED section starts at y = 1097. Feed
    was the last full row. Plunge was cut by the window edge.
  - Chart labels overlap: "Depth table 1×D ——— Vendor DOC 1×D".
  - Two closed drawers read "Recommended · 23" and "Limits · 170 · 18
    over". The numbers have no unit and no explanation.
- Screenshots: `j1_09_passes_tab.png`, `j6_03_generating.png`.
- Frequency: every session. Severity: Medium.

#### F24. One icon, four meanings

- Job and step: job 1 and job 2, Passes tab.
- What happened: the "⚡" icon is (1) a button at the top right of SAFE CUT,
  (2) a mark before "2.73" beside Depth/pass, (3) a button beside Strategy,
  (4) a mark inside the Feed, Plunge, Spindle and Chipload fields. "⚡ 2.73"
  has no label. Feed, Spindle and Chipload each have a lock icon; one is
  blue.
- Screenshot: `j1_09_passes_tab.png`.
- Frequency: every session. Severity: Medium.

#### F25. Entry settings are in two tabs

- Job and step: job 7, find the helix settings.
- What happened: Entry style, Helix radius, Helix pitch and Entry clearance
  are in Passes. The Linking tab has a section "ENTRY & EXIT" that holds
  only "Lead-in / out".
- Screenshots: `j6_03_generating.png`, `j7_03_linking_and_machine_crop.png`.
- Frequency: sometimes. Severity: Medium.

#### F26. Project-wide simulation settings are in a closed drawer

- Job and step: job 7, find the simulation resolution.
- What happened: no visible surface showed the resolution control or the
  feed modulation control. From the source (`ui/sim_op_list.rs`): they are
  in the closed drawer "Setup & run" of the Simulation left panel. The
  drawer name uses the word "Setup", which is also a workspace name.
- More from the source: the program has no search field for settings. The
  hover text of "Preferences…" says only "The memory budget of the app",
  but Preferences has five more sections.
- Screenshot: `j1_11_simulation.png`.
- Frequency: sometimes. Severity: Medium.

#### F27. One concept with two names, and two concepts with one name

- Job and step: all jobs.
- One concept, different names:

| Concept | Names on screen or in messages |
|---|---|
| The file | "Job" (File menu), "project" (toasts, MCP) |
| The simulation area | tab "Simulation", panel title "Verification" |
| A tool | "6mm flat" (run sheet), "End mill Ø6.00" (Toolpaths), "End Mill Ø6.00 mm" (Simulation) |
| An operation number | "#1" (dock), "TP0" (warnings) |
| Alignment pins | "Alignment pins", "Pin setup", "Dowels" |
| A height | "Retract" and "Top height" (fields), "Retract Z" (message) |
| The machine | "Shapeoko Pro XXL" (rail), "Preset: Custom" (panel) |
| An operation kind | "Parallel finish" (GUI), `drop_cutter` (MCP) |
| Limit state | "within / exceeding" (Warnings), "load / exceeds" (play bar) |
| A material | "White Oak" and "Oak, white" are two list entries |

- Two concepts, one name:
  - "Feed" is a feed rate in Passes and a height plane in Heights.
  - "Stale" is "out of date" and "not complete" (F13).
  - "Setup" is a workspace, a fixture orientation and a drawer ("Setup &
    run").
  - "Origin" in the Stock panel is the stock corner position; the work zero
    is a different thing.
- Frequency: every session. Severity: Medium.

#### F28. Internal words in operator text

- Job and step: all jobs.
- Examples, as written on screen or in a warning:
  - "The value is written; it is a warning (ruling Q6)."
  - "outside the safe envelope: machine rigidity The point is past…" (two
    sentences joined with no stop)
  - "body · gantry push not modelled", "body · depth force budget sets it"
  - "Lineage · 18", "Annotation 105", "no shoe", "✓ live"
  - "Force line: Ks 31.0 · F_edge 2.43" (no units)
  - "Generator item", "Generation trace", "Span — (playhead outside any
    span)"
  - "Rest claims", "Pencil claims", "Territory clip"
  - "Feeds: 1.00× available across 1 toolpaths"
- Screenshots: `j1_04_stock_panel.png`, `j1_08_readiness_blocked.png`,
  `j1_13_sim_warnings.png`, `j4_02_deviation_navigate.png`,
  `j2_05_rivmap_chain_stale.png`.
- Frequency: every session. Severity: Medium.

#### F29. The left panel is too narrow for its text

- Job and step: all jobs.
- What happened: the left panel is about 215 px wide. A Toolpaths row read
  "3D Adaptive 1 End mill Ø…". A Simulation row read "3D Adaptive 1 End
  Mill Ø6.00 mm ⚠ r" and cut the warning text after one letter. The
  viewport beside it was 1340 px wide.
- Screenshots: `j1_10_generated.png`, `j1_11_simulation.png`.
- Frequency: every session. Severity: Medium.

#### F30. Layout and small items

- The right panel has a different width in each workspace. The viewport
  edge was at x = 1580 (Toolpaths), 1640 (Setup) and 1617 (Simulation). The
  view cube moves at each workspace change.
- A toast covers the "Modified" mark, the last lines of the inspector and
  the end of the timeline.
- The dock group "Off | Box | Solid" has no label. It is the stock display.
  Its value changes with the workspace.
- The legend chips read "Toolpaths · #1 | Moves · #1 | Entry markers · #1".
- The simulation timeline has two rows of bars with no label.
- "Cancel all jobs" is in the viewport dock, not beside "Generate All".
- The status bar writes 1156 triangles as "1 156".
- The Heights tab is clear: a diagram, five rows, "Auto" on each row.
- The running state is clear: "7/8 Finish tier 1 (R1.0)" below the button.
- Screenshots: `j1_06_tools_added.png`, `j1_10_generated.png`,
  `j2_02_stale_op_heights.png`, `j6_03_generating.png`.
- Frequency: every session. Severity: Low.

### Consistency between the GUI and the MCP tools

#### F31. GUI and MCP differences

- The Tool Library window listed five catalogs. `list_tool_library`
  returned six; "v_bits (16)" was not in the window. Screenshot:
  `j1_05_tool_library.png`.
- The catalog names are file stems ("my_roughing"). The window puts "new
  catalog name / Create" above the list.
- `list_toolpaths` returned `"status": "Done"` together with `"stale":
  true` and `"run_state": "out_of_date"` for one row.
- `set_ui_view` documents a `feeds` properties tab. The inspector has four
  tabs: Geometry, Passes, Heights, Linking.
- `generation_status` said the memory budget source is "default half of
  RAM". The start log said "memory budget from the settings file".
- `set_ui_view` cannot select a setup or a tool, so an agent cannot show
  those two panels.
- Frequency: sometimes. Severity: Medium.

## Part 4. Proposals

Each proposal is short and names the findings it answers. The order is by
value for a daily user.

1. **Keep results with the project** (F01). Save the toolpaths and the last
   simulation summary beside the project file. Show the project name and
   the save time in the status bar. Add recent files and Save As.
2. **Keep the old simulation as a dimmed reference** (F02, F03, F18). After
   an edit, show the last result with an "out of date" band. After a run,
   put the playhead at the end. Show the last and the new cycle time
   together.
3. **One findings list with one count rule** (F04, F05, F06, F11, F14). All
   surfaces read one list: Toolpaths banner, Simulation, Readiness, status
   bar, export. Each surface shows the same count per severity.
4. **Each verdict names its cause and goes to it** (F06, F07). Write the
   first blocking reason as text beside "Not ready". Make each Readiness
   row a link to the operation and the field.
5. **Group and wrap the warnings** (F05). One row per cause with a count
   ("57 rapids through stock: Retract 11 mm is below Top 20 mm"). Wrap long
   lines. Put advisories in a closed group.
6. **Defaults that pass the program's own checks** (F16, F11). A new
   operation starts inside the safe envelope. A new Face starts at depth 0
   where the model is at the stock surface.
7. **Fields first on the Passes tab** (F09, F24). Put Stepover, Depth/pass
   and Speed above the charts. Give each use of "⚡" its own icon or a
   label.
8. **A one-step export from Readiness** (F08). Show "Export with last
   settings" beside "Export G-code…".
9. **Run the holder check with the simulation** (F10).
10. **A word list with one name per concept** (F27, F28). Select one name
    per row of the F27 table. Remove ruling ids and model terms from
    operator text.
11. **Text for each state mark** (F12, F13). Add a state word to each row
    or a legend. Use "not complete" for a missing operation and "out of
    date" for an edit. Make the status bar count the current operations.
12. **Frame the stock** (F20). Import, load and Reset View frame the stock
    box inside the free viewport area.
13. **A compare view** (F18, F19). A per-operation table in the Project tab
    (time, distance, peak load, deviation range). Show the deviation scale
    while the colours are on.
14. **Wider left panel, fixed right panel width** (F29, F30).
15. **One place for entry settings and for project settings** (F25, F26).
    Move Entry style to "Entry & exit". Show Resolution and Feed modulation
    without a closed drawer. Add a settings search.
16. **Setup flip in the run sheet** (F21). One row per setup change: turn
    direction, axis, zero.
17. **MCP parity** (F31). Show all catalogs. Give `list_setups` the datum
    and the rotation. Let `set_ui_view` select a setup and a tool. Use one
    status word per toolpath row.
