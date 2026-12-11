# rs_cam GUI: menus, drop-down lists and structure, 2026-12-11

This file is the second pass of the review in `FINDINGS.md`. It covers the
information architecture (IA): menus, drop-down lists, context menus,
drawers, panels and windows. It does not repeat the findings F01 to F31.

## How the evidence was made

- The new MCP tool `ui_input` plays a click, a hover, a scroll or a key in
  the GUI window. `screenshot_gui` then captures the open menu or list.
- Each finding names its image. An image with `montage` in its name holds
  crops of some captures side by side. The full captures (`m01` to `m97`)
  are in this folder.
- The window was 1600 x 1000 points (the eight menu captures: 1400 x 700).
- The project was the dome job (one STL, two tools, two operations).
- The binary was built from the working tree: commit `25554763d`, the
  `ui_input` edits, and the unfinished edits of a different session in
  core and simulation code. No finding here reads a simulation number.

Frequency: **E** each session, **S** sometimes, **R** rarely.
Severity: **High** (wrong result or lost work is possible), **Medium**
(lost time each time), **Low** (polish).

## Part 1. The ten IA findings to fix first

| Rank | Finding | Freq. | Severity |
|---|---|---|---|
| 1 | M10. "+ Add Obstacle" adds at once, "Cancel" keeps it, and then each operation fails with a message that does not name the obstacle | S | High |
| 2 | M06. The add-operation list is one flat list of 25 items | E | Medium |
| 3 | M14. A "⚡" icon is a button that changes a value with one click | E | High |
| 4 | M01. The menu bar does not hold the work of the program | E | Medium |
| 5 | M15. All viewport options: 40 rows in a box of 330 x 400 points | E | Medium |
| 6 | M04. Three drop-down styles and two label positions | E | Low |
| 7 | M07. One tool has four names | E | Medium |
| 8 | M03. The Setup rail: unlabeled "+", three row controls, no import | E | Medium |
| 9 | M17. The export wizard window moves between steps | E | Low |
| 10 | M11. The Machine panel shows code names and has two machine lists | S | Medium |

## Part 2. Findings (observations only)

### Menus

#### M01. The menu bar does not hold the work of the program

- Image: `m_menus_montage.png`, `m01_menu_file.png`.
- Observed: eight menus hold 35 items.
  - **Toolpath** holds two items: "Generate All" and "Plan multi-tool
    finishing…". It has no item to add, generate, duplicate, enable or
    delete an operation.
  - **Tools** holds one item ("Tool Library…"). **Help** holds one item.
  - **Edit** holds Undo, Redo and "Delete Selected". It has no Duplicate,
    Rename, Copy or Paste.
  - **Workspace** lists the four workspaces. It shows no mark on the
    current one and no shortcut.
  - **View** lists nine camera items with no shortcut text. The shortcut
    window gives `1 / 2 / 3 / 4` and `F` for five of them. View holds no
    display item (wireframe, grid, stock, viewport options).
  - **Simulation** holds "Check Holder Clearance", which is a check of the
    project and not a playback command.
- Expected: a user who does not know where a command is can find it in a
  menu, with its shortcut.
- Frequency E. Severity Medium.

#### M02. The File menu

- Image: `m01_menu_file.png`, `m02_menu_file_direct_export.png`.
- Observed:
  - Four import items, one for each file format (STL, SVG, DXF, STEP).
  - "Open Job…" and "Save Job". No New, no Save As, no recent files.
  - The word is "Job" here and "project" in each message and each MCP
    tool (also F27).
  - "Direct export (skip wizard)" is a sub-menu. With one setup it holds
    one item, "All toolpaths".
  - "Export Setup Sheet…" and "Export SVG Preview…" have no shortcut.
- Expected: one Import item (the file dialog filters the formats), Save
  As, and a recent list. The daily export is one item, not a sub-menu.
- Frequency E. Severity Medium.

#### M05. The Keyboard Shortcuts window is taller than the window

- Image: `m10_keyboard_shortcuts.png`, `m11_keyboard_shortcuts_scroll.png`.
- What I did: Help > Keyboard Shortcuts… in a window of 1000 points.
- Observed: the list is longer than the window. The title bar and the
  close button are above the top edge, and the end of the list is below
  the bottom edge. The mouse wheel does not scroll it. Escape closes it.
- Observed: `F`, `Ctrl+A` and `Tab` are each in the list two times.
- Frequency S. Severity Medium.

#### M08. Context menus are thin and not the same

- Image: `m54_crop.png`, `m_toolpath_rail_montage.png`,
  `m_setup_rail_montage.png`, `m_setup_models_tools_montage.png`.
- Observed:

| Row | "…" button | Right-click | Items |
|---|---|---|---|
| Operation (Toolpaths) | yes | same menu | Generate, Cutting moves, Rapid moves, Disable, Duplicate, Move Up, Move Down, Delete |
| Setup header (Toolpaths) | yes | — | "Regenerate setup only" |
| Setup row (Setup) | no | yes | "Remove Setup…" |
| Model row (Setup) | no | yes | "Reload from disk", "Delete" |
| Tools header (Setup) | yes | — | "Manage library…", "Add tool ▸" |
| Operation row (Simulation) | no | no menu | — |
| Timeline (Simulation) | no | no menu | — |

- The operation menu has no Rename, no "Move to setup", no Isolate (the
  shortcut `I` exists) and no "Simulate to here".
- The verbs differ: "Remove Setup…", "Delete" (model, operation),
  "Remove" (obstacle).
- Frequency E. Severity Medium.

### The Setup workspace

#### M03. The Setup rail

- Image: `m20_setup_base.png`, `m_setup_rail_montage.png`,
  `m25_models_selected.png`.
- Observed:
  - A "+" button with no label is below the setup rows. One click adds
    "Setup 2" at once. The same "+" in the Toolpaths rail opens a list.
  - The four top rows end in three different controls: Stock and Machine
    have ">", which opens a panel; Models has ">", which opens a tree, and
    the ">" does not turn; Tools has "…", which opens a menu.
  - No control in the rail imports a model. Import is in the File menu
    only. The Tools row has "Add tool".
  - The rail shows a tool by its geometry ("End Mill Ø6.00 mm"). The name
    of that tool is "6mm flat" (M07).
- Frequency E. Severity Medium.

#### M09. The tool panel

- Image: `m_tool_panel_montage.png`.
- Observed:
  - The panel shows "✓ saved" while the status bar shows "Modified".
  - "Save to library:" has a text field with the hint "catalog e.g.
    end…". The user must type a catalog name; the field is not a list.
  - "Cuts at centre: Yes / No / ?": the "?" is a button with no label.
  - Labels end in a colon in this panel and in the Stock, Machine and
    Setup panels. Labels in the operation inspector have no colon.
- Frequency S. Severity Low.

#### M12. The stock material list

- Image: `m_stock_machine_montage.png` (left).
- Observed: each row of the material list shows two arrows, for example
  "Wood ▶   ▸". One arrow is in the label and one is from the menu.
- Observed: the panel shows "Force line: Ks 58.5 · F_edge 4.59" (also F28).
- Frequency S. Severity Low.

#### M11. The Machine panel

- Image: `m_machine_montage.png`.
- Observed:
  - "Preset:" lists three machines. "Library: Import… ▾" lists one more
    machine by its file name, `shapeoko_pro_xxl_scylla`. A machine is in
    one list or the other.
  - "Import… ▾" looks like a command, and it is a drop-down list.
  - The open "Rigidity" drawer shows two code names with raw values:
    `adaptive_woc_factor 0.25 x D` and `force_budget_n 35.32243336966…`
    (the number is cut at the panel edge).
  - The Collet list is cut at the bottom ("ER20 mini nut" is half
    visible) and shows no scroll bar.
  - "Head: Unmodelled head" and "Rigidity: hobby grade default" are
    drawer titles that also state a value.
- Frequency S. Severity Medium.

#### M10. An obstacle: add, cancel, and the fault message

- Image: `m_setup_panel_montage.png` (right), `m45_obstacle_after_cancel.png`.
- What I did: Setup 1 > "+ Add Obstacle", then "Cancel" in the form.
- Observed:
  - The form replaces the Setup panel. It has Apply, Cancel and a red
    Remove. No other panel in the program has Apply.
  - After "Cancel", "Obstacle 1" is in the list of the setup, enabled,
    with the default box (30 x 15 x 20 mm).
  - `generate_all` then fails for both operations: "cannot keep to its
    Model Silhouette machining boundary: with Center containment, a
    6.000 mm tool and a +6.000 mm boundary offset, no area of the boundary
    is left … Use a smaller tool, less boundary offset, or another
    containment." The message does not name the obstacle.
  - After "Remove", both operations generate again.
- Expected: "Cancel" on a new obstacle removes it. A fault that an
  obstacle causes names the obstacle.
- Confirmed on a clean build: the simulation session ran the saved job
  through the CLI at commit `a21477cbc`, and both operations refuse there
  too. The fault is in core, not in the GUI.
- The fault is old: the job also refuses at `4c9c8413d` and at `e2089b491`
  (2026-12-09). The refusal is from `boundary_collapse_of` in
  `session/compute/generation.rs`. That session recorded it as an open
  defect and did not fix it.
- Repro job: `~/.cache/rs_cam_simperf/obst/` holds `dome_job_obstacle.toml`
  and the control job.
- Frequency S. Severity High.

#### M13. The Setup panel

- Image: `m40_setup_panel.png`, `m_setup_panel_montage.png`.
- Observed:
  - "Remove Setup" is the first control, directly below the name.
  - "XY Method" is cut in the closed list ("Corner Probe (Front-L…").
  - "All models (unconstrained)" is blue text that looks like a link.
  - The same panel is the right panel of the Toolpaths workspace when no
    operation is selected. There it is 60 points wider and "Z Rotation"
    is on one line.
- Frequency S. Severity Low.

### The Toolpaths workspace

#### M06. The add-operation list

- Image: `m51_add_toolpath_menu.png`, `m_toolpath_rail_montage.png`.
- What I did: clicked the "+" at "Setup 1".
- Observed:
  - One list of 25 operations under two headings: "2.5D (from a drawing
    or STEP faces)" with 12 items, and "3D (from a mesh: STL or STEP)"
    with 13 items. The list is 800 points high. In a window of 700 points
    it does not fit.
  - No group for the purpose (roughing, finishing, drilling, engraving).
    The one 3D roughing operation is the second item, between two
    finishing operations.
  - The names do not follow one pattern: "Parallel finish" (small f),
    "Pencil Finish", "Waterline", "Steep/Shallow", "Geodesic body +
    edges", "Inlay pocket (V walls)", "VCarve".
  - The project has one STL and no drawing. All 12 2.5D items stay
    active.
  - A tooltip needs about one second. The Unified Finish text is "Bands
    the surface by true-surface slope and runs waterline/scallop/raster
    per band".
  - The button is a small "+" with no label. The empty Setup 2
    shows a full "Add toolpath" button.
- Expected: groups by purpose, the common operations first, an item that
  cannot run on this project shown as not available with the reason.
- Frequency E. Severity Medium.

#### M07. One tool has four names

- Image: `m_geometry_tab_montage.png`, `m_setup_models_tools_montage.png`,
  `m97_plan_multitool.png`.
- Observed, for the tool that the user named "6mm flat":

| Surface | Text |
|---|---|
| Tool panel title | "6mm flat" |
| Setup rail, and the open Tool list | "End Mill Ø6.00 mm" |
| Closed Tool list of the operation | "End mill Ø6.00" |
| Operation row | "End mill Ø…" (cut) |
| Plan multi-tool finishing | "6mm flat" |

- With two 6 mm end mills in a project, the Tool list of an operation
  shows two equal rows.
- The Tool list ends in "Add from library…" and "New tool…". This is the
  one place where a tool is added from the operation.
- Frequency E. Severity Medium.

#### M14. The "⚡" icon is a button that changes a value

- Image: `m_passes_montage.png` (frames 2 and 3).
- What I did: clicked the "⚡" at the top right of "SAFE CUT".
- Observed: "Depth/pass" changed from 3.0 to 2.73 mm. No text told me
  before or after the click. The same glyph is also a mark inside the
  Feed, Plunge and Spindle fields and beside the Strategy list (F24).
- Expected: a button that writes a cutting value has a text label.
- Frequency E. Severity High.

#### M16. The status line of an operation

- Image: `m_geometry_tab_montage.png` (frame 2), `m_tabs_montage.png`.
- Observed:
  - "Ready ⓘ 3": a click on "ⓘ 3" opens three lines. The third line is
    cut: "No cutting feed cap stated: travel rate…".
  - The Passes tab ends in three closed drawers with counts and no noun:
    "Recommended · 23", "Limits · 170 · 16 over", and above the tabs
    "Lineage · 19".
  - A red line reads "✕ first slot · chip max 15 % over limit · until
    modulated ⓘ".
  - The Advanced drawer of a 3D Adaptive holds "Detect flat" and
    "Ordering: Global" with no unit or hint.
- Frequency E. Severity Medium.

#### M15. All viewport options ("More")

- Image: `m70_viewport_more.png`, `m_viewport_more_montage.png`.
- Observed:
  - About 40 options are in a box of 330 x 400 points that scrolls. Five
    wheel steps are necessary to see the end.
  - More than half of the rows are not available. Each such row has a
    second line with the reason, so the box shows about six options at a
    time.
  - The box holds work commands: "Compute rest…", "Plan…", and "Generate
    all" and "Generate all & show" three times each.
  - "Reach" shows as selected and not available at the same time, with
    the line "Your choice is kept. The surface draws plain."
  - The last line reads "Per operation: eye, C and R are on each
    operation row." The operation rows show a dot and "…" only.
- Expected: a list of what the user can draw now. Rows that cannot draw
  are in a closed group. A view list holds no generate command.
- Frequency E. Severity Medium.

### Shared controls

#### M04. Three drop-down styles and two label positions

- Image: `m33_stock_panel.png`, `m_tool_panel_montage.png`,
  `m_geometry_tab_montage.png`, `m_export_montage.png`.
- Observed:
  - Style 1: a small box with a small arrow (tool, machine and setup
    panels).
  - Style 2: a box with a large arrow (stock Material).
  - Style 3: a box of the full column width (operation inspector).
  - The label is left of the control in each panel. In the export wizard
    the label is right of the control: "[GRBL ▾] Controller".
  - A choice of two or three values is a segmented control in some places
    ("mm / inch", "Yes / No", "Off / Cap only / Full") and a list in
    others ("Material: Carbide / HSS", "Entry style").
- Frequency E. Severity Low.

#### M18. Controls that look active and are not

- Image: `m84_sim_traces_chip.png`, `m80_sim_base.png`.
- Observed in Simulation: the chips "✓ load 1/2", "✕ exceeds 1/2" and
  "traces 2" have a border and a fill as a button has. A click does
  nothing.
- Observed: each metric card has two icons with no label. One opens a
  trace window. The trace window says "ceiling 0.13"; the card says
  "limit".
- Observed: the toast "MCP: Generating all toolpaths…" stayed on the
  screen after the job was complete.
- Frequency E. Severity Low.

#### M19. Escape leaves the Simulation workspace

- What I did: pressed Escape in Simulation with no menu open.
- Observed: the program changed to the Toolpaths workspace. In the other
  workspaces Escape with no menu open changes nothing. The source
  (`app/input.rs`) confirms that this is by design.
- Expected: Escape closes or cancels. It does not navigate.
- Frequency S. Severity Low.

### Windows

#### M17. The export wizard

- Image: `m90_export_wizard.png`, `m_export_montage.png`.
- Observed:
  - The window is centred again for each step, so its top edge moved from
    y = 250 to 257 to 270 over three steps. The step row and the Back and
    Next buttons move with it. Three of my clicks on the step row missed
    for this reason.
  - Step 1 shows "No PostLimits set — values pass through unclamped."
  - Step 3 has three small italic lines above the controls ("Post
    default: G54", "Post emits: G21 (mm)", "Project default: 10.000 mm")
    that carry the values in force.
- Frequency E. Severity Low. (F08 covers the number of steps.)

#### M20. Preferences

- Image: `m12_preferences.png`, `m_prefs_montage.png`.
- Observed:
  - Seven sections. The File menu hover text for the item is "The memory
    budget of the app" (F26); memory is one section of seven.
  - Display holds a list of overlay defaults with three states per row
    (Workspace, On, Off). The list scrolls inside the page and shows no
    scroll bar.
  - "Present mode" in Diagnostics is a vertical list of single buttons;
    each other choice in the window is a horizontal segmented control.
  - A click on "Automation (MCP)" showed the Diagnostics page again in my
    capture. I did not check this a second time.
  - "Window width 1400, height 700": the program starts at 700 points
    high, and two surfaces do not fit in that height (M05, M06).
- Frequency R. Severity Low.

#### M21. Plan multi-tool finishing

- Image: `m97_plan_multitool.png`.
- Observed:
  - The flat end mill "6mm flat" shows "tip radius R3.00 mm".
  - The header reads "setup #0". Each other surface reads "Setup 1".
  - Section names: "LADDER", "REGIONS". Options: "Coarse tool skips fine
    islands", "Split shallow regions into monotone cells".
- Frequency R. Severity Low.

## Part 3. Proposals

Short, and after the findings. Each one is a proposal, not an observation.

1. **One add-operation picker** (M06): groups Roughing, Finishing, 2D,
   Drilling, Engraving; one naming pattern; items that cannot run here
   shown as not available with the reason. Use it for the rail "+" and
   for a new Toolpath > Add item.
2. **Make the menu bar complete** (M01, M02): each command of a row menu
   is also in a menu with its shortcut. One Import item. Add Save As and
   recent files. Move viewport options into View.
3. **One row menu pattern** (M08, M03): each row (setup, model, tool,
   operation, obstacle) has "…" and right-click with the same base items:
   Rename, Duplicate, Delete. Use one verb, "Delete".
4. **One name for a tool** (M07): the user name first, the geometry
   second, in each list.
5. **A labelled button for each write** (M14): replace the "⚡" button
   with text such as "Use 2.73". Keep the glyph as a mark only.
6. **One drop-down component and one label position** (M04, M12), with
   one rule: two or three values are a segmented control.
7. **Obstacle form** (M10): add the obstacle on Apply. Name the obstacle
   in the boundary fault.
8. **Viewport options** (M15): two columns or a side panel; a closed
   group "Not available now"; no generate commands.
9. **Fit the smallest window** (M05, M06): each list and window
   scrolls inside 700 points.
10. **No code names on the screen** (M11, M12, M16, M17, M21): a sentry
    that scans the UI strings for snake_case and for names such as
    `PostLimits` can hold this.
11. **Keep `ui_input` in the gate**: a script can open each menu and list
    and save the images, so a later review compares the images of two
    builds.
