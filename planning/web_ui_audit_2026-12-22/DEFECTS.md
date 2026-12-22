# Defects in the present app, found by the audit

S1 and S2 are fixed in the working tree (2026-12-22, not committed). No other
fix is made. **Checked**: the lead read the code and agrees. **Reported**:
an agent reported it with a citation, and the lead did not check it. Nobody ran
the app to reproduce these, except where the row says "seen".

## Safety

| # | Defect | Status |
|---|---|---|
| S1 | The selection panel shows "1 closed loop is not cut" when core says that the cut frees the part. "No open side" and "stops short" have the same fault. `ui/properties/selection_section.rs:1413` | Fixed: core `SelectionNote::headline`; test `a_note_row_states_the_real_cut_s1` |
| S2 | MCP `collision_check` ignores its `index` and checks the first toolpath that qualifies. `app/mcp/simulation.rs:213` | Fixed: the reply names the toolpath; a check that cannot start answers at once (before, the caller waited with no answer); a busy lane refuses |
| S3 | The "frees the part" note is not in the export warnings, and the CLI does not show it | Reported |
| S4 | The holder check covers one toolpath only. The GUI states this | Reported |
| S5 | Menu exports write no run book, and the per-setup export has no setup header | Reported |
| S6 | The setup sheet compares only `face_up` for a flip; the G-code header also compares `z_rotation` | Reported |
| S7 | The test `a_mesh_model_gives_its_part_outline_ra` fails at HEAD: the default Profile cuts 0.0023 mm into the part on `stepped_block.step` (tool centre 2.9977 mm from the part, tool radius 3 mm). The cause is not known. Operator ruling 2026-12-22: leave it for another day | Seen, with and without the S1 fix |

## Lost work

| # | Defect | Status |
|---|---|---|
| L1 | Delete of a toolpath has no confirm and no undo | Checked |
| L2 | No MCP write makes an undo step | Checked |
| L3 | A machine library save replaces an entry with no message; library files have no lock | Reported |
| L4 | Some drafts stay open after another project loads. `controller/io.rs:585` | Checked in code; effect not seen |
| L5 | "Add setup" in the pin wizard writes at once, and Cancel keeps it | Reported |

## Wrong or different behaviour

| # | Defect | Status |
|---|---|---|
| B1 | MCP simulation and collision checks start only when a frame is painted | Checked |
| B2 | Automatic regeneration can wait while the window is hidden. `app.rs:1044` | Checked in code; effect not seen |
| B3 | A coarse rest cell gives a question in the GUI and a refusal in MCP | Checked |
| B4 | Two GUI validators of one toolpath give different text and checks | Reported |
| B5 | `compare_rest_with_fresh` blocks the interface while it generates | Reported |
| B6 | An unknown `span_kind` refuses in one MCP read and is no filter in another | Reported |
| B7 | A comment promises a toast when an added toolpath has no tool; the code shows none by design | Checked |
| B8 | Nine command rows have no caller outside tests | Checked by text search |

## Interface and review tools

| # | Defect | Status |
|---|---|---|
| U1 | The keyboard focus ring has no caller in the app | Checked |
| U2 | `screenshot_gui` ignores the asked size on Wayland and gives no warning | Seen |
| U3 | `get_ui_widgets` gives inverted rectangles for widgets off the screen | Seen |
| U4 | Text sits 2 to 3 points too high in some controls; toasts cover fields; thumbnail labels overlap lines | Seen |
