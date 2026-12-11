# GUI fix plan, from the review of 2026-12-11

Status: active. The operator accepted the five recommendations of Part 1
on 2026-12-12 and asked for parallel work. Stages 0 and 1 started on
2026-12-12; the designs of Stage 1 item 3 and Stage 2 are in progress.

Source: `FINDINGS.md` (F01 to F31) and `IA_FINDINGS.md` (M01 to M21).
Each stage lists the findings that it closes.

## Rules for each stage

- One stage goes to one implementer agent. The lead reviews by path and
  commits.
- A stage that changes a visible surface is judged by screenshots. The
  agent cannot use MCP tools, so the lead takes the images with
  `ui_input` and `screenshot_gui` before and after.
- A shared rule gets one owner in `ui/components/`. A stage does not
  repair one panel and leave the same fault in the next panel.
- No old shape stays. A renamed label or a moved control is stated in
  the commit.
- Each stage ends with: the folder sentries, `rs_cam_viz --lib`, clippy,
  and the product docs that the root `CLAUDE.md` names.

## Part 1. Rulings that the plan needs

Each recommendation is now a ruling (operator, 2026-12-12).

| # | Question | Recommendation |
|---|---|---|
| R1 | Which word: "Job" or "project"? (M02, F27) | "Project" on each surface. MCP, CLI and the file format use it already. |
| R2 | The groups of the add-operation picker (M06) | Roughing, Finishing, 2D cuts, Holes, Engraving and inlay. Names follow one pattern: noun first, no "Finish" suffix inside the Finishing group. |
| R3 | Does a project file keep its results? (F01) | Not in this plan. It is a core and file-format change. Stage 8 only makes the state after a load honest and one click from current. |
| R4 | The export wizard (F08, M17) | One page with sections and the last values kept. The seven steps go. "Direct export" becomes the main Export button. |
| R5 | Escape in Simulation (M19) | Escape closes or cancels only. It does not change the workspace. |

## Part 2. Stages

### Stage 0. The instrument: a capture atlas

Closes: nothing alone; each later stage uses it.

- `ui/automation.rs` records the id, label, rectangle and enabled state of
  a few widgets. Record each menu, list, tab, drawer and row button, and
  give the snapshot to MCP as a new read tool (`get_ui_widgets`).
- A script under `scripts/` reads the widget list, opens each menu and
  list with `ui_input`, and saves one image for each to a folder.
- Result: no coordinate is typed by hand, and two builds give two image
  sets to compare.
- Proof: the script on the dome job gives an image for each surface that
  `IA_FINDINGS.md` names.

### Stage 1. Faults that can give a wrong result

Closes: M10, M14, F11, F04, F14.

1. **Obstacle form (M10).** "+ Add Obstacle" opens the form on a draft.
   Apply adds the obstacle; Cancel adds nothing. The refusal from
   `boundary_collapse_of` names each enabled obstacle that removed area,
   and says so before it says "smaller tool".
2. **The "⚡" write (M14).** The button gets text ("Use 2.73 mm"). The
   glyph stays as a mark only and has one meaning (F24, Stage 2).
3. **One verdict owner (F11, F14, F04).** The cut-into-model state, the
   limit state and each count come from one core door. The Toolpaths
   banner, the Simulation row, Readiness, the status bar and the export
   warnings read that door. A sentry compares the surfaces on the
   two-setup dome job.
- Proof: the M10 repro job (`~/.cache/rs_cam_simperf/obst/`) gives a
  message that names "Obstacle 1"; the F11 job shows the same verdict on
  four surfaces.

### Stage 2. Shared components and one vocabulary

Closes: M04, M07, M08, M12, F24, F27, F28 (part), M09 (labels).

1. One drop-down component: one arrow, one width rule. The stock
   material list loses its second arrow.
2. One form row: label left, no colon, unit inside the field.
3. One rule: two or three fixed values are a segmented control; more are
   a list.
4. One row menu: "…" and right-click open the same menu on each row
   kind. Base items: Rename, Duplicate, Delete. One verb: "Delete".
5. One function gives the label of a tool: the user name, then the
   geometry. Each list, row and wizard calls it.
6. One function gives the label of a setup and of an operation ("Setup
   1", never "setup #0"; "#1", never "TP0").
7. The naming table of F27 becomes a word list in `ui/CLAUDE.md`, with
   one word for each meaning.
- Proof: the atlas of Stage 0, before and after, for each panel.

### Stage 3. Menu bar, add-operation picker, keys

Closes: M01, M02, M05, M06, M19, F26 (hover text).

1. Menus hold each command that a row menu or a toolbar holds, with its
   shortcut text. One command table is the owner; the menu bar, the row
   menus and the shortcut window read it (`ui_command.rs` has the table
   for MCP reach already).
2. File: one Import item, New, Open, a recent list, Save, Save As,
   Export, Preferences, Quit (R1 wording).
3. Toolpath: Add (the picker), Generate, Generate all, Duplicate,
   Enable or disable, Delete, Plan multi-tool finishing.
4. View: the camera items with shortcuts, the display mode, the viewport
   options.
5. The add-operation picker (R2): groups, one name pattern, an item that
   cannot run on this project greyed with the reason, a short plain
   tooltip. The rail "+" becomes "+ Add toolpath".
6. The shortcut window is built from the command table, scrolls, and
   fits 700 points.
7. Escape per R5.

### Stage 4. Setup workspace

Closes: M03, M09, M11, M13, F29, F22 (part).

1. Rail: each of Stock, Machine, Models, Tools is a row with the same
   controls: click selects, a chevron that turns opens the tree, "+"
   with a label adds ("+ Import model", "+ Add tool", "+ Add setup").
2. Machine: one machine list (presets and library files together), with
   "Save as…" and "Manage…" beside it. The Rigidity drawer shows plain
   labels and rounded values.
3. Tool panel: "Save to library" is a list of catalogs. The "saved" mark
   reads the same state as the status bar.
4. Setup panel: "Delete setup" moves to the row menu. The panel has one
   width in both workspaces.
5. Each list scrolls inside the window and shows a scroll bar.

### Stage 5. Operation inspector

Closes: F09, F25, M16, F28 (part), F07.

1. Passes: the daily fields (stepover, depth, stock to leave, feeds)
   first; the two charts go into a drawer that keeps its state.
2. Entry settings in one tab (F25).
3. The status line: "Ready" or the reason in words. The "ⓘ 3" notes
   open as full lines. Drawer titles get a noun ("23 recommended
   values", "170 limits, 16 over").
4. A blocked operation states its reason in the inspector (F07).

### Stage 6. Viewport options and dock

Closes: M15, F30, F23, F19, F20.

1. The catalogue becomes a panel of two columns that lists what can
   draw now. Rows that cannot draw go into one closed group with the
   reason. No generate command in it.
2. The dock gets labels for the stock control. "Cancel all jobs" moves
   to the status bar job area.
3. The deviation colour gets a scale on the screen (F19). A load and a
   generate frame the work (F20).

### Stage 7. Simulation and Readiness

Closes: F02, F03, F05, F06, F10, F15, F17, F26, M18, F12, F13.

1. After a run the playhead is at the end, and the stock shows the
   result (F03).
2. A stale edit keeps the last result on the screen with a "stale" band
   and one "Re-run" button (F02).
3. Warnings: one row for each finding, full text on demand, most severe
   first (F05). Readiness rows link to the cause (F06).
4. Holder clearance runs with the simulation (F10).
5. Resolution and feed modulation move out of the closed drawer to the
   run row; "Record generator trace" moves to Diagnostics (F26).
6. Chips that do nothing lose the button look, or get the action that
   their look states (M18).

### Stage 8. Project state, export

Closes: F01 (part, R3), F08, M17, F16, F21.

1. After a load, one banner states "No results in this session" and
   offers "Generate all" (F01).
2. Export per R4. The window does not move between sections.
3. The run sheet of a two-setup project states the flip (F21).

### Stage 9. The sentry for words

Closes: F28, M11 (code names), M17, M21.

- A test scans the UI string literals for snake_case, type names
  (`PostLimits`), ruling ids ("ruling Q6") and 0-based "#0" labels, with
  a non-vacuity anchor.

## Part 3. Order and size

| Order | Stage | Size | Depends on |
|---|---|---|---|
| 1 | 0 Atlas | small | — |
| 2 | 1 Wrong-result faults | medium | — |
| 3 | 2 Shared components | medium | 0 |
| 4 | 3 Menus and picker | medium | 2 |
| 5 | 4 Setup workspace | medium | 2 |
| 6 | 5 Inspector | medium | 2 |
| 7 | 6 Viewport options | medium | 2 |
| 8 | 7 Simulation, Readiness | large | 1, 2 |
| 9 | 8 Project state, export | medium | 2 |
| 10 | 9 Word sentry | small | 2 to 8 |

Stages 0 and 1 are independent and can start now. Stage 2 goes before
each panel stage, so that a panel is changed one time only.

## Part 4. Not in this plan

- F18 (compare two ways to cut one feature): a new feature, not a fix.
- F01 in full (results in the project file): see R3.
- The tool library window and the pin wizard were not in the second
  pass. Capture them with the atlas of Stage 0 before Stage 4.
