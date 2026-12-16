# GUI fix plan, from the review of 2026-12-11

Status: paused by the operator on 2026-12-12 (to save tokens). No agent
runs. Resume from the "State on 2026-12-12" section at the end of this file.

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

## State on 2026-12-12 (pause)

Done and committed:

- Stage 0: MCP `get_ui_widgets` and the widget records
  (`stage0_report.md`, `ATLAS_PROCEDURE.md`).
- Stage 1 item 1a (obstacle form: Apply adds, Cancel adds nothing) and
  item 2 (text labels on each button that writes a cutting value)
  (`stage1ab_report.md`).
- Stage 1 item 3, steps S1 to S3: the core verdict door
  `session/verdict.rs`, the sentry `one_verdict_on_every_surface_s1c`,
  and the GUI readers (`STAGE1C_DESIGN.md`, `stage1c_s1_report.md`,
  `stage1c_s3_report.md`).
- Stage 2 part P1: the kit (`DropDown`, `choice::pick`, `RowMenu`)
  (`STAGE2_DESIGN.md`, `stage2_p1_report.md`). No call site uses it yet.

Open, in this order:

1. **Operator ruling: the obstacle geometry defect** (Stage 1 item 1b,
   `stage1ab_report.md`). `subtract_keepouts` adds an obstacle as a raw
   hole, and the boundary offset runs after it. An obstacle inside a
   boundary with an offset loses its keep-out zone with no message; an
   obstacle on the boundary edge gives the false "no area left" refusal.
   Lead recommendation: fix it (a true difference, after the offset), one
   test for each case. Until then the refusal text does not name the
   obstacle.
2. Verdict step S4: MCP and CLI readers and the core deletions
   (`ProjectVerdict`, `Severity::is_actionable`).
3. Verdict follow-up from S3: wire `banner_line` into the Toolpaths
   inspector and delete `collect_diagnostics` (F11 is open until then);
   put a "cuts into the model" finding first in Readiness; show a check
   that did not run as "Not checked" again (rapid collisions, holder
   clearance); add the verdict line to `ui/CLAUDE.md` (the file is full).
4. Stage 2 parts P5 step 1 (core label functions), then P2, P3, P4 and
   P5 in parallel, then P5 step 3.
5. Stages 3 to 9.
6. The lead takes before and after captures with `get_ui_widgets` and
   `ui_input` (`ATLAS_PROCEDURE.md`). No capture was taken for the work
   of 2026-12-12: the running GUI binary is older than these commits.

## State on 2026-12-15

- Committed `eccdcb59d` (2026-12-12): verdict step S4 (MCP and CLI), the
  labels (P5), the Setup-side panels and the rails on the kit (P3, P4).
- Committed `f0c36f674`: Stage 1 item 1b, G-KEEPOUT
  (`stage1b_keepout_report.md`). Open from it: under `Inside`, an obstacle
  that only the tool term brings in is not named; reds that are also red
  without the change (opgolden 36 rows, 26 of them not in the known list;
  lateral_setup 3; core --lib 8 of 3006; w4 check 6).
- Uncommitted partial work: Stage 2 P2 inspector (`ui/feeds/envelope.rs`,
  `toolpath_panel.rs`, red test w3g) and Stage 3 (`OpGroup` in
  `compute/catalog.rs`, emptyadd test).
- Committed Stage 2 P2 (`stage2_p2_report.md`). Lead ruling on the tool
  box: the closed box keeps a compact form, because `ToolConfig::label()`
  ("T3 Ball Nose Ø6.00 mm (R3.00)") truncates at 340 points (W3g). The
  list and the hover show `label()`. P5 step 3 does NOT delete
  `short_label`: it makes the compact form start with the tool number
  ("T3 Ball nose Ø6.00"), so the tool number is the same on each surface.
  IC1 cap Pocket Passes 42 -> 43: the envelope caution takes its own line.
- Stage 3 done (P1 `b709aa436`, P2 `1bacd8e04`, P3 `fd293475f`, P4
  `d2b86e0fb`, P5 next commit; `STAGE3_DESIGN.md`, `stage3_p*_report.md`).
  Lead fixes in it: Ctrl+S/O and export keys run while a text field has
  focus; Open and New project clear the undo history. Open: a full viz
  `--lib` run hung 2 times in 9 (stuck in
  `compute::worker::tests::with_no_settings_the_budget_is_half_of_the_system_memory`
  with `app::mcp::commands` threads waiting; ptrace is off, so no stacks);
  the Geodesic template hover is about 150 characters; pick mode takes
  Escape before Preferences (before P5 too); no capture yet.
- Next: P5 step 3 of Stage 2 (the compact tool text starts with the tool
  number), the captures, then Stage 4.

## State on 2026-12-15 night (Stage 6 in work)

The operator asked for Stage 6 (viewport options) before Stage 4, after a
walk through the viewport menus. Stage 2 P5 step 3 and Stage 4 wait.

- Design: `STAGE6_DESIGN.md` (`050c59f90`), seven parts P1 to P7. The
  rule: a control lives with its owner (an eye on the object row, a legend
  chip, an inspector map row, the dock, the View menu). P6 deletes the
  "More" popup and the "All viewport options" window.
- Lead rulings are in the design file ("Rulings"): L1 to L7. L5: the
  "Moves" chip shows while a result can draw. L6: "Show all" becomes the
  row "Draw: Selected | All" (P4 builds it). L7: one row per map; the
  label is the map name, the one action is "Show on model" / "Hide" or the
  compute action.
- WAIT FOR THE OPERATOR: O1 (Reach stops its own start in Toolpaths) and
  O2 (a toolpath selection no longer starts pick mode). Each reverses an
  earlier operator request. No part changes these.
- Done: P1 `76e4d0de9` (the eye component; the glyph scan reads all of
  `src/ui/` and finds no missing glyph), P2 `77ee2ec4d` (eyes on the Stock,
  Models and toolpath rows; "Show all" eye), captures `949688ed1`
  (`s6_p2_*.png`). Reports: `stage6_p1_report.md`, `stage6_p2_report.md`.
- P1 also removed a stale entry of `component_contracts_up2` (red since
  Stage 2 P2, `d1ad8962a`). After that, all 89 source-scan test files of
  viz ran green.
- Open from Stage 6: the cause of the `*` in "Toolpath * Plan…" (the
  source holds U+25B8 and the fonts paint it); the stock eye turns off
  only Solid when MCP set Box and Solid together (P5: one stock display
  action); `sim_op_list.rs` keeps its own eye (named in the eye sentry).

### Stage 6 state on 2026-12-16 (P1 to P4 done)

- P3 `4e1e5c9e5`: one inspector row per map (Reach, Rest, Regions, Tiers,
  Pin ghost); eyes on the Obstacles and Alignment pins headers. Kit rule:
  a `PropRow` with an action keeps a well of `INSPECTOR_COMBO_WIDTH` in
  the 240-point rail (the cause of the red `ic1` gate). Captures
  `60acc4dd6` (`s6_p3_*.png`).
- P4 `1faa69561`: a legend chip is a switch with ONE popover and shows its
  scale ends (F19); the legend is one line with "+n"; "Draw: Selected |
  All" under Generate All (L6). `b7d9d55a8`: ruling L8, a chip with a
  scale comes before "Moves"; captures `s6_p4_*.png`.
- P5 `b533dcf1c`: View ▸ Display lists the overlays from the registry
  (Setup 16, Toolpaths 34, Simulation 35); the O key and
  `ActionId::ViewportOptions` are deleted; `ViewAction::SetStockDisplay`.
- P6 `536767aa9`: the dock per §2.5; the "More" popup, the "All viewport
  options" window and `context_rail.rs` are deleted (2,080 lines out);
  "Cancel all jobs" in the status bar; the span rows of the Moves popover
  are one line of switch chips. Captures `2f60511db` (`s6_p6_*.png`).
- P7a `4a066f2ca`: L10 the Simulation dock is two lines; the Guides menu
  stays open; L9 a one-row group is a direct item of View ▸ Display; the
  reason, hover and MCP texts name the new homes; `OverlayRow::context`
  deleted.
- P7b `dee8157f5`: F20, `frame_work` frames the stock and the models in
  the free rect above the dock; the distance is derived (`frame_pose`);
  the first-result rule frames once. The free rect and the rule flag live
  in `CameraState`, not `ViewportState` (a deviation from §2.7; the
  registry sentry requires it).
- STAGE 6 IS BUILT, except O1 and O2. Final captures: `s6_p7_*.png` and
  `s6_before_after.png`.
- Gate record for the whole stage: each part ran its sentries, every
  source-scan test file of viz (89 to 100 files), viz `--lib` (748),
  `rs_cam_mcp` (42) and clippy on viz and mcp. NOT run: the whole viz
  suite (about 200 files), the core gates, `/verify`. Run one full gate
  before a push.
- Stage 2 P5 step 3 is done (`9aa404797`). Stage 4 is done: see the
  next section.
- WAIT FOR THE OPERATOR, not built: O1 (Reach default) and O2 (pick mode
  on select).
- Open: the viz `--lib` hang flake came a third time (2026-12-16, with
  the release GUI idle; the rerun passed). No capture yet of the Regions
  row, the Tiers row and a Rest row with a computed map. The cause of the
  `*` in "Toolpath * Plan…" was never found; the window that showed it is
  deleted. The deleted dock test held the only source pin that the view
  cube sends `ToggleProjection` (a behaviour test still covers it). The
  legend chip "Moves · none" shows in Simulation with no selection.

### Stage 4 state on 2026-12-16 (built)

Design and rulings L1 to L11: `STAGE4_DESIGN.md` (`01fe76075`). Reports:
`stage4_a_report.md` to `stage4_d_report.md`. Captures: `s4_*.png`.

- A `f9e2af0f8` (P6, P1): scroll bars show at rest; the rail rows have one
  shape; "+ Import model", "+ Add tool", "+ Add setup". L9: an empty list
  shows its "+" line at once.
- B `ea40bf631` (P2, P3): ONE Machine list (presets, library, "Save as…",
  "Manage…"; L10: "Save as…" is a list item, not a row action); core owns
  the Rigidity labels and rounding ("Adaptive stepover", "Force budget").
- C `1f4d0d8e5` (P4): `UiCommand::SaveToolToLibrary`; "Save to library"
  is a catalog list; "✓ saved" is gone; a draft reads "● Not applied".
- D `068a211b6` (P5): the inspector is 340 in Setup and Toolpaths under
  one panel id; "Delete setup" lives in the row menu only.
- `0d54c587a`: a look at the Machine or the Post panel no longer marks
  the project "Modified" (an older fault that the captures showed).
- Gates per part: every source-scan test file of viz plus the part tests
  (104 files), viz `--lib` (750), `rs_cam_mcp` (42), clippy. NOT run: the
  whole viz suite, the core gates, `/verify`.
- Open from Stage 4:
  - a new project shows the stock as "100 × 100 × 0 mm";
  - the GUI starts in the Toolpaths workspace on a new project while the
    guide says "Import a model" (F22);
  - about 18 viz tests draw an inspector panel at their own 280;
  - the viz `--lib` hang flake came a fourth time (agent D, rerun green);
  - M13 rest ("XY Method", "All models (unconstrained)") goes to Stage 5;
    the Simulation right width (F30) and the Simulation rail row (F29) go
    to Stage 7;
  - the Setup-side files join the w6 scan after Stage 5.
- Next: Stage 5 (operation inspector): see the next section.

### State on 2026-12-16, later (Stage 6 closed; Stage 5 in work)

- `91b639951`: the Stock row of the Setup rail prints an unset thickness
  as "—", not as 0.
- Stage 6 is closed. The operator ruled on O1 and O2 on 2026-12-16
  (`STAGE6_DESIGN.md`, last section). P8 `348b7109f`:
  - O2: a selected toolpath starts no pick mode; "Pick" starts it.
  - O1: Reach stays on by default. L11: a workspace keeps the operator's
    value of each viewport option, so a hidden Reach stays hidden on a
    workspace round trip. L12: Preferences ▸ Apply shows a moved default
    at once. L13: the map row action reads "Show".
- Stage 5: design and rulings L1 to L15 in `STAGE5_DESIGN.md`. Parts:
  - P1 `641289aec` (built): the status line says the reason ("Blocked:
    Tool fact not stated"); `OpReport::status_text`; notes wrap.
  - P2 (in work): a drawer header reads a count with a noun.
  - P3: the Passes charts go into one drawer after the feeds card.
  - P4: the 3D Rough entry rows move to Linking.
  - P5, P6: `PanelTitle`, the M13 rest, the Setup-side files join w6.
- Questions that wait for the operator:
  - O3: the Charts drawer of the Passes tab, open or closed by default.
    It is built open.
  - O4: a project with no model opens in Toolpaths while the guide says
    "Import a model". Lead recommendation: open in Setup.
- Open from Stage 5 P1:
  - F07 (b): an op with no result and a wrong tool reads "Not generated";
    the cause is only the hover of the red Tool row (part P1b).
  - The face "Tool fact not stated" does not name the fact.

### State on 2026-12-16, evening (Stage 5 P1 to P4 built; P5 next)

- P2 `742ab98ff`: a drawer header reads a count with a noun.
- P3 `2e37f1877` (captures `e40b7928c`): the Passes tab shows the daily
  fields first; the two charts are ONE "Charts" drawer after the feeds
  card. Break: `properties_tab: "feeds"` is refused; new
  `set_ui_view passes_charts`.
- P4 `e41726f7d`: the 3D Rough entry rows are in "Entry & exit" on
  Linking. Break: the ids `passes.entry_style` and so on are `linking.*`.
- `9f57a2963`: the viz `--lib` hang is fixed. `ThreadedComputeBackend::drop`
  lost a wake notice (no lane lock). Stress test
  `a_backend_that_drops_at_once_joins_its_lanes`.
- Next: P5 (`PanelTitle`, the M13 rest, setup.rs, stock.rs, post.rs,
  obstacles.rs and pins/* join w6). The brief was sent once and the agent
  was stopped before any edit (usage limit); send it again. Then P6, then
  Stages 7 to 9 (a designer agent first for each).
- Still open: O3, O4, part P1b (F07 b), `ToolpathTab::parse` accepts
  "feeds". One slow test: `drawn_field_rows_match_the_painted_rows_w3f`
  runs over 60 s in a full `--lib` run.
- The running GUI is the P4 build; the release binary on disk is from
  `9f57a2963`.

- Operator rulings, 2026-12-16 evening (`STAGE5_DESIGN.md`, last
  section): O3: the Charts drawer starts open (as built; closed). O4: a
  project with no model opens in Setup (to build, its own part).

### State on 2026-12-16, night (Stage 5 P5 and O4 built; P6a in work)

- P5 `448b3700d`: `PanelTitle` on each panel ("Setup", "Stock",
  "Machine", "Post processor"); M13 closed; `stock.rs`, `post.rs` and
  `pins/*` are in the w6 scan. Lead rulings L16 to L18.
- O4 `77ea5d7ec`: the workspace follows the project at open (no model:
  Setup; a model: Toolpaths, lead ruling L24). The app starts in Setup.
  The whole viz suite ran for it (214 targets green after two fixes).
- P6 design `aaddc1093` (`STAGE5_P6_DESIGN.md`): `ItemRow`, `ButtonRow`,
  the GRBL preview as a `DataTable`; parts P6a, P6b, P6c. Lead rulings
  L19 to L23. P6a is in work.
- The operator rules from the captures on three built points (L22): the
  Caution "M6 ignored" in the GRBL preview (P6b), the layout of the
  Simulation boundary row (P6c), five captions as section headers.
- The operator can overrule L24 ("keep the workspace" for a project with
  a model): one function, `registry::workspace_at_open`.
- Lead gate list: `s10gate.sh` (121 files) now holds
  `folder_maps_name_real_files_f140`.
- Open: part P1b (F07 b); `ToolpathTab::parse` accepts "feeds"; the tests
  with a bare `state.workspace = ..` write (`o4_report.md`); the camera at
  the app start sits close to the empty stock.

### State on 2026-12-17 (Stage 5 closed; Stage 7 P0 next)

- P6a `a02c1666e`, P6b `efa9d4cdf`, P6c `7b2bdf343`: the setup lists,
  the machine panel, the head section, the tool panel and the model
  panel are kit-only; the GRBL preview is one `DataTable`. Lead closure
  in each `stage5_p6*_report.md`. Stage 5 is closed.
- The L22 point "the layout of the Simulation boundary row" needs no
  operator view: `draw_simulation_panel` and `toolpath_row_controls.rs`
  are dead in the app (S7-L9).
- Stage 7 design `7ef1c3fea` (`STAGE7_DESIGN.md`), lead rulings S7-L1 to
  S7-L9. Operator rulings O5 (Q1: an edit keeps the old result under
  "Out of date") and O6 (Q2: a drill reads "Not checked" for the holder).
- Order: P0 (delete the dead Simulation inspector), P1 (F03), P2, P3,
  P4 (F10), P5 (F05/F06), P6 (F26), P7 (M18, F15, F17); then F29/F30.
- Open: part P1b (F07 b); `ToolpathTab::parse` accepts "feeds"; the w6
  scan skips `properties/mod.rs` and `getting_started.rs`; the tests with
  a bare `state.workspace = ..` write; the start camera.
