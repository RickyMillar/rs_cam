# Round four brief: the rest of the app

Start only after the lead accepts round three. Same look, same rules, same page state. The audit files hold the full
content of each surface: `../web_ui_audit_2026-12-22/areas/`. Read the area file before you draw its surface.

## Setup workspace (A02, A03)

- The run order strip becomes a setup strip: each setup is a card with a picture of the stock in its real orientation.
- One inspector for the selected item: stock, setup, model, tool, machine, post, obstacle, stock change.
- The part in the 3D view shows the datum, the face up, obstacles, pins and stock changes. Drag where a drag has a clear
  meaning; each dragged value also has a field.
- Pins: the plan view and the flip animation stay. The two wizard steps (Dowels, Place) stay.
- Tool editor: the tool drawing carries the dimensions. Tools from the library in the same panel.
- Machine: the few values that a person changes first; kinematics, head, dust shoe and `$$` import one step deeper.

## Toolpaths, what round three does not cover (A04, A06)

- Add an operation: the groups of the present menu, each with a small picture of the cut.
- Row menu acts. Pick items on the part: pick bar, selected items list, rules, findings.
- Vendor cutting data, the recommendation card, project feeds with bulk apply.
- The multi-tool finishing planner: tool ladder and tier map preview.

## Readiness and export (A09)

- The verdict first, then the checks, each with a button that goes to the cause.
- The 7 wizard steps (post, layout, coordinates, tool change, pauses, preview, save) in one page if a person can still
  follow them; else keep the steps. The present choice and the G-code preview stay visible.
- A finding never blocks an export. It asks for confirmation (operator rule: never refuse a job).
- Run book and setup sheet.

## Shell and states (A01)

- New project with nothing in it, load warnings, load refusal, unsaved changes, lost connection to the engine,
  a long run, a refused value, keyboard shortcuts, preferences.

## Proof

- `COVERAGE.md`: one row for each `surface` row of A01 to A09: shown at (place in the page), or later (with a reason).
  A script compares the table with the audit files and fails on a missing id.
- The checks and pictures of round three, for each workspace.
