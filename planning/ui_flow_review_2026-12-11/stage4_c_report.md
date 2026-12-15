# Stage 4, agent C: P4 (the Tool panel "Save to library" and the draft mark)

Base: HEAD `ea40bf631`. No commit. Design: `STAGE4_DESIGN.md` §2.4, lead
rulings L4 and R-C1 to R-C4 of the brief.

## What changed

- `ui_command.rs`: new row `UiCommand::SaveToolToLibrary`, wire name
  `save_tool_to_library`, args `SaveToolToLibraryArgs { catalog: String,
  tool: ToolId }`, in the tool-library block before
  `SaveMachineToLibrary`. Surfaces: `gui: Reached`, `mcp: Skip("no wire
  tool writes the per-user tool library")`, `cli: Skip("the batch CLI reads
  the library and never writes it")` (the sibling texts). The module doc
  count changes: "ten file-store rows" → "eleven", "those 13 rows" →
  "those 14 rows".
- `controller/events/mod.rs`: one dispatch arm, after
  `DedupeToolCatalog`.
- `controller/events/model.rs`: new handler `save_tool_to_library(catalog,
  tool)` before the machine library block. It reads the PROJECT tool by
  `ToolId` from the session, calls `tool_library::add_or_replace_tool`, then
  `set_status` with the texts of the old panel ("Saved '{name}' in {path}"
  or "Replaced '{old}' with '{name}' in {path}"), or
  `report_tool_library_error("Save tool failed", ..)`. Then
  `refresh_tool_library_snapshot`. No `mark_edited` (R-C4). A `ToolId` that
  is not in the project gives a `tracing::warn!` and no write.
- `ui/properties/tool.rs`:
  - `draw` takes `events: &mut Vec<AppEvent>`.
  - The mark: "✓ saved" is deleted. "● modified" → "● Not applied"
    (L4), with Apply and Revert, only while the draft differs. With no
    difference the panel draws no mark row (R-C3).
  - New fn `draw_save_to_library`: ONE `PropRow::new("Save to library")`
    with ONE `DropDown` (salt `tool_save_catalog`, local id
    `save_catalog`, so `tool.save_catalog`). Closed face "Choose a
    catalog…". The open list reads `list_libraries()` (only in the
    closure, so only while open), then a separator, then "New catalog…".
    A catalog click sends the command at once (R-C1). "New catalog…"
    opens (a second click closes) ONE `PropRow::new("Name")` with the
    action "Save"; a non-empty trimmed name sends the command and closes
    the row.
  - The list and the Name row are in one `add_enabled_ui(!modified)`. The
    disabled hover is "Apply or revert the edit first." (R-C2).
  - Deleted: the text field "Save to library", the direct
    `add_or_replace_tool` call, the panel status line.
- `state/panels.rs`: `tool_catalog_name: String` and
  `tool_catalog_status: String` are gone. New `tool_new_catalog:
  Option<String>` (`None` = the Name row is closed). No
  `tool_save_catalog` (R-C1).
- `ui/properties/mod.rs` (not in the owned list; a call-site edit that the
  new `draw` parameter needs): `draw_tool_selection` takes `events`, and
  the `Selection::Tool` arm passes it.

## Automation ids

| Gone | New |
|---|---|
| `tool.save_to_library` (the text field of the row) | `tool.save_catalog` (drop-down; the items record under `tool.save_catalog.`) |

The old id is inferred from the row label; no test named it. The Name row
of "New catalog…" records under its row label; the tool fields also hold a
"Name" row. The id of the second record is not checked.

## Tables the new command joined

Only the `for_each_ui_command!` row and the dispatch match. The compiler
asked for no other match. `command_surface_completeness` is green with the
row (`gui: Reached` has its constructor in `ui/properties/tool.rs`).

## Deviations

1. `ui/properties/mod.rs` is edited (2 lines plus the signature wrap): the
   panel needs `events` to send the command.
2. The Revert hover changes from "Discard these edits and restore the saved
   values." to "Discard these edits and restore the project tool." Reason:
   the word "saved" there claims the M09 state that R-C3 removes.
3. The Name row hover: "Save this tool in a new catalog with this name."
   (a hover, not a panel sentence; it follows the Machine sibling).
4. The Name row "Save" is in the same disabled scope as the list, so an
   edit made while the Name row is open cannot save the project tool past
   R-C2.

## Initialiser audit

`PanelDrafts` derives `Default`. `grep -rn "tool_catalog|PanelDrafts {"`
over `crates/` finds no other initialiser: no controller fixture, no MCP
initialiser, no project IO, no setup sheet field. The field is a UI draft
only.

## Moved pins

- `the_inspector_text_is_bounded_ic1.rs`, Tool cap 18 → 17. Measured with
  the cap at 0: "Tool: 17 visible text rows". The "✓ saved" row is gone; a
  draft equal to the project tool draws no mark row.
- `component_contracts_up2`: the raw `DragValue` allowance of `tool.rs`
  stays 1. The edit adds no raw use. No allowance changed.

## Injections (each restored with `command cp -f`; `cmp` clean)

| # | Edit | Red test |
|---|---|---|
| 1 | `if let Some(catalog) = picked.filter(\|_\| false)` (no send) | `a_catalog_item_sends_the_save_command_s4`, `new_catalog_opens_..` |
| 2 | `name.as_str()` in place of `name.trim()` | `new_catalog_opens_the_name_row_and_save_sends_the_command_s4` (line 299, the empty name saved) |
| 3 | `add_enabled_ui(true, ..)` | `an_edited_draft_disables_the_list_and_reads_not_applied_s4` (line 351) |
| 4 | `self.state.gui.mark_edited()` in the handler | `the_handler_saves_the_project_tool_and_marks_no_edit_s4` (line 444, dirty) |
| 5 (design §4 inj. 4) | `let _ = rs_cam_core::io::tool_library::add_or_replace_tool;` in `tool.rs` | `the_tool_panel_writes_no_library_file_s4` |

After restore: `test result: ok. 5 passed; 0 failed`.

## The new test

`crates/rs_cam_viz/tests/the_tool_saves_to_a_catalog_list_s4.rs`, 5 tests.
The library isolation is `rs_cam_core::settings::install_paths` with
`tool_library: Some(<temp dir>)` (the door agent B used), behind a static
`Mutex` because the folder is one value of the process. The test asserts
`RS_CAM_TOOL_DIR` is unset and that `library_dir()` is the temp folder
before any write, and removes the folder at the end.

## Gates

All through `scripts/cargo_lane.sh`, `-j 4`, `--test-threads 2`. `df -h /`:
178 GB free.

1. Batch of 13 binaries (ic1 at the old cap 18, before the re-measure):
   `the_tool_saves_to_a_catalog_list_s4`, `command_surface_completeness`,
   `the_feeds_modal_holds_one_scope_dc5a`, `viewport_draws_selected_only_wp27`,
   `component_contracts_up2`, `the_inspector_text_is_bounded_ic1`,
   `the_inspector_bad_states_w0`, `panel_drafts_leave_egui_memory_ui09`,
   `file_dialogs_run_off_the_frame_f218`, `mcp_wire_surface_pin`,
   `ui_string_hygiene`, `every_side_panel_fits_its_width_g_panelfit`,
   `the_machine_list_is_one_list_s4`. All ok; the `test result:` lines
   (`-q` prints no binary name): 17, 27, 4 (2 ignored), 3, 2, 3, 8, 3, 7,
   3, 5, 2, 13 passed; 0 failed.
2. The grep of the brief over `tests/` finds only `component_contracts_up2`,
   `the_inspector_text_is_bounded_ic1`, `the_machine_list_is_one_list_s4`
   and the new test: all in batch 1.
3. After the cap 17: `the_inspector_text_is_bounded_ic1`
   `test result: ok. 7 passed; 0 failed`; the new test `ok. 5 passed`.
4. `cargo test -p rs_cam_viz -q --lib` (timeout 300): `test result: ok.
   749 passed; 0 failed; 2 ignored`. The known flake did not hang.
5. `cargo test -p rs_cam_mcp -q`: `ok. 42 passed`; doc tests `ok. 0
   passed`.
6. Clippy `-p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`: the
   first run was red on the new test only (a wildcard arm in `saves`, an
   `expect` on an `Option`). Fix: an `if let` in `saves`;
   `clippy::expect_used` joins the file `#![expect]`. Second run: rc 0.
   After that fix (the last edit, a test file only): the new test `ok. 5
   passed`.
7. `rustfmt --edition 2024 --check`: clean on each changed file.

## Not done

- The capture of design §3 P4 step 3 (screenshots): agents do not run the
  GUI. The lead captures.
- No advisor tool is available in this session; no advisor call.
- MCP wire: no change (`mcp_wire_surface_pin` green).

## Lead closure (2026-12-16)

- Reviewed by path. The edit of `ui/properties/mod.rs` (the event list
  goes to `draw_tool_selection`) is accepted.
- Lead gates: 104 viz test files green (every source-scan file and the
  part tests), viz `--lib` 749 passed, `rs_cam_mcp` 42 passed, clippy on
  viz and mcp clean, release build from this tree.
- Capture: `s4_c_tool_save_list.png` (the list open; no catalog clicked,
  so the operator's library is not written). At the 280 wide Setup
  inspector the closed face reads "Choose a ca…"; check again after P5.
