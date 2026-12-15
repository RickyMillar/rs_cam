# Stage 4, agent B: P2 (the one Machine list) and P3 (the Rigidity drawer)

Base: HEAD `f9e2af0f8`. No commit. Design: `STAGE4_DESIGN.md` §2.2, §2.3,
lead rulings L2, L3.

## P2: the one Machine list

- `ui/properties/machine_panel.rs`: the new fn `draw_machine_list` replaces
  the "Machine preset" row and `draw_machine_library_row`. ONE row
  `PropRow::new("Machine")` with the action "Save as…" holds ONE `DropDown`
  (local id `list`, so `machine.list`). The open list holds:
  1. the header "Presets" and `MachineProfile::presets()` (a click calls
     `apply_machine`, as before);
  2. the header "Library" and `machine_library::list()`. The panel reads the
     folder only inside the closure, so only while the list is open. A click
     sends `AppEvent::ImportMachineFromLibrary(name)`. The header shows only
     when the library holds a machine;
  3. a separator and "Manage…", which sends
     `UiCommand::OpenMachineLibrary(NoArgs)`.
- The closed face is the rule of today: the preset name, or
  "{name} (edited)". The face reads `presets.get(i)`, so the
  `#[expect(clippy::indexing_slicing)]` on `draw_machine_panel` is gone.
- "Save as…" opens the Name row (`PropRow::new("Name")`, a `TextEdit`, the
  action "Save"). A second click on "Save as…" closes it. "Save" with a
  name that is not empty sends `UiCommand::SaveMachineToLibrary(trimmed)`
  and closes the row. The controller status line is the one result
  message.
- Deleted: the direct `machine_library::load` + `apply_machine`, the direct
  `machine_library::save`, the `mark_edited()` after a library file save,
  the `OneLine` status line, the "Library" row with "Import…", the
  "Save as" row of today.
- `ui/components/drop_down.rs`: `group_header` is `pub(crate)` (doc line
  added). No other change.
- `state/panels.rs`: `machine_library_name: String` and
  `machine_library_status: String` are gone. New:
  `machine_save_name: Option<String>` (`None` = the Name row is closed).

### Automation ids

| Gone | New |
|---|---|
| `machine.preset` (drop-down) | `machine.list` (drop-down) |
| `machine.machine_preset` (field) | `machine.machine` (field) |
| `machine.import_from_library` (drop-down), `machine.library` (field) | items under `machine.list.` |
| `machine.save_as` (field) | `machine.name` (field, only while the Name row is open) |

### Initialiser audit

`PanelDrafts` derives `Default`. `grep -rn "machine_library_name|machine_library_status|PanelDrafts {"`
over `crates/` finds no other initialiser: no controller fixture, no MCP
initialiser, no project IO, no setup sheet field. The field is a UI draft
only.

## P3: the Rigidity drawer

- Core `machine/mod.rs`: `RigidityValue` gains `label: &'static str` and
  `decimals: usize`; new `RigidityValue::display()` =
  `format!("{:.*}", decimals, value)`. `values()` fills:
  `adaptive_woc_factor` → "Adaptive stepover", unit "× Ø", 2 decimals;
  `force_budget_n` → "Force budget" (L2), unit "N", 1 decimal.
- The unit text of the factor changes from `"x D"` to `"× Ø"` (design §2.3).
  The only reader of `values()` is the Machine panel (`grep -rn`).
- `draw_rigidity_section` reads `row.label` and `row.display()`. It formats
  no number.
- MCP `inspect_machine` does not read `values()`; the wire is unchanged.

### L3 proof table

Test `machine::tests::each_preset_rigidity_value_prints_back_to_its_value_l3`
(core `--lib`). The industrial class has no default set, so the classes
with values are hobby only. Each row holds (strict `<` half of the last
digit, so a tie such as 0.125 at 2 decimals fails):

| Preset or class | Value | Stored | Printed |
|---|---|---|---|
| preset Generic Wood Router | Adaptive stepover | 0.25 | `0.25 × Ø` |
| preset Generic Wood Router | Force budget | 35.32243336966621 | `35.3 N` |
| preset Shapeoko (1.5kW VFD) | Adaptive stepover | 0.25 | `0.25 × Ø` |
| preset Shapeoko (1.5kW VFD) | Force budget | 35.32243336966621 | `35.3 N` |
| preset Shapeoko (Makita RT0701C) | Adaptive stepover | 0.25 | `0.25 × Ø` |
| preset Shapeoko (Makita RT0701C) | Force budget | 35.32243336966621 | `35.3 N` |
| class hobby grade | Adaptive stepover | 0.25 | `0.25 × Ø` |
| class hobby grade | Force budget | 35.32243336966621 | `35.3 N` |

Each value holds. P3 did not stop.

Note for the lead: "within half of the last printed digit" holds for each
value that is not a tie, because `{:.*}` rounds to the nearest. The test
catches a tie only. The printed `35.3 N` hides `0.02243…` N.

## Tests

New file `crates/rs_cam_viz/tests/the_machine_list_is_one_list_s4.rs`:

- `a_library_item_and_manage_send_their_doors_s4` (egui harness, the real
  `properties::draw`): opens `machine.list`, finds the three presets, a
  library item and "Manage…". A library item click sends
  `ImportMachineFromLibrary("s4_shop_router")`, and the session machine
  does not change in the draw. "Manage…" sends `OpenMachineLibrary`.
  Isolation: the test installs a temporary folder
  (`std::env::temp_dir()/rs_cam_s4_machine_list_<pid>`) through
  `rs_cam_core::settings::install_paths` and asserts that
  `library_dir()` is that folder before it writes. It refuses to run when
  `RS_CAM_MACHINE_DIR` is set (the variable wins over the installed path).
  It removes the folder at the end.
- `save_as_opens_the_name_row_and_save_sends_the_command_s4`: "Save as…"
  opens the Name row; "Save" sends `SaveMachineToLibrary("s4 router")`
  (trimmed) and closes the row. No controller runs, so no file is written.
- `the_machine_panel_reads_and_writes_no_library_file_s4`: source scan,
  comments cut. Anchor: `.automation("list")` and
  `ImportMachineFromLibrary`. Needles: `machine_library::load(`,
  `machine_library::save(`, `mark_edited(`.

### Injections

| Injection | Result |
|---|---|
| 3: `let _ = rs_cam_core::io::machine_library::load("injection");` in `draw_machine_list` | `the_machine_panel_reads_and_writes_no_library_file_s4` red: "machine_panel.rs holds `machine_library::load(`". Restored with `command cp -f`, `cmp` same. |
| L3: `decimals: 2` → `1` for the factor | L3 test red: "Adaptive stepover = 0.25 prints \"0.2\"; \|0.2 - 0.25\| = 0.04999999999999999 is not under half of the last digit (0.05)". Restored, `cmp` same. |

The L3 assert uses `diff < half * (1.0 - 1e-9)`. Without the factor
`1 - 1e-9`, this injection stays green: the float difference
`0.04999999999999999` is below `0.05`.

### Moved pins

- `tests/the_inspector_text_is_bounded_ic1.rs`: Machine cap 19 → 17. The
  measure (`--nocapture`): "Machine: 17 visible lines, 36 galleys, 0
  multi-line, 0.0 excess width". Reason: one Machine row replaces the
  three rows "Machine preset", "Library" and "Save as".
- No other test needed an edit.

## Breaks

- Automation ids gone: `machine.preset`, `machine.import_from_library`
  (and the field records `machine.machine_preset`, `machine.library`,
  `machine.save_as`). New: `machine.list`, `machine.machine`.
- State: `PanelDrafts::machine_library_name`, `machine_library_status`
  gone; `machine_save_name` new.
- Core API: `RigidityValue` gains `label`, `decimals`; `display()` new; the
  factor unit text `"x D"` → `"× Ø"`.
- Text: the panel no longer prints "Imported '…' (copy)" or "Saved to …"
  below the row; the controller status line prints the result.
- No wire change; no MCP text change.

## Deviations from the design

- The design says the row action "Save as…" sits on the Machine row and the
  list uses `DropDown`. `DropDown::in_row` does not give back the
  `action_clicked` of its row, and `drop_down.rs` is mine for
  `group_header` only. So the row is `PropRow::new("Machine").action(..)
  .show(ui, |ui| DropDown::new(..).automation("list").show_ui(..))`. The
  drop-down draws in the control column of the row, as `in_row` does; the
  record label is "Machine" through the field guard of the row. The one
  difference: the closed box hover is the face text only, not the face
  plus the row hover (the row has no hover).
- The "Library" header shows only when the library holds a machine. The
  old hover "The library is empty." is gone; "Manage…" stays.
- No advisor tool is in this session, so the plan had no advisor call.

## Gates

All gates ran after the last code edit and after both files were restored
from the injections. Each ran through `scripts/cargo_lane.sh` in `timeout`.

| Gate | Result |
|---|---|
| core `test -p rs_cam_core -q --lib machine` | ok. 83 passed; 0 failed; 2944 filtered out |
| viz batch (12 files: s4, p11c, f218, ui09, up2, h2, ic1, w0, g_panelfit, command_surface_completeness, mcp_wire_surface_pin, ui_string_hygiene) | 12 × ok: 17, 27, 4 (2 ignored), 3, 2, 3, 4, 3, 7, 3, 2, 2 passed; 0 failed |
| `test -p rs_cam_viz -q --lib` (`timeout 300`) | ok. 749 passed; 0 failed; 2 ignored (no hang, one run) |
| `test -p rs_cam_mcp -q` | ok. 42 passed; ok. 0 passed (doc) |
| clippy core + viz + mcp `--all-targets -D warnings` | rc 0; the one warning line is the future-incompat note of `nom`, `quick-xml` |
| `rustfmt --edition 2024 --check` on the six files | clean (no diff in `machine/mod.rs`; the file had no other diff) |

`grep -rlE` of the brief over `crates/rs_cam_viz/tests`, `crates/rs_cam_cli/tests`
and `crates/rs_cam_mcp/`: each viz hit is in the batch above. The other hit is
`tests/fixtures/stale_cards/face_and_rest_rough.toml` (a machine file key, not
moved). No cli or mcp hit. `mcp_wire_surface_pin` is green: no wire change.

## Not done

- The captures of §3 (P2 step 4, P3 step 3): no GUI run here.
- `crates/rs_cam_core/src/machine/CLAUDE.md` and
  `ui/properties/CLAUDE.md` are not edited (not owned).

## Lead closure (2026-12-16)

- L3 restated: the core test now asserts an exact round trip for the
  stated stepover factor; the force budget keeps the nearest-value check.
- L10: "Save as…" moved from the row action into the list
  (`machine_panel.rs`); the test asserts that it does not show beside the
  closed list and that the list item opens the Name row.
- Lead gates after these edits: core `--lib machine` 83 passed; 103 viz
  test files green; viz `--lib` 749 passed; `rs_cam_mcp` 42 passed;
  workspace clippy clean (before L10), viz and mcp clippy clean (after).
- Capture: `s4_b_machine_list.png` (the list open, Rigidity open). At the
  280 wide Setup inspector the closed box reads "Generic Wo…" and the
  Rigidity label reads "Adaptive stepove…"; check both again after P5
  (340).
