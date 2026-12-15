# Stage 2, part P2: the operation inspector on the kit (report)

Date: 2026-12-15. Agent: rs-cam-implementer. No commit.

## What changed, per file (line ranges in the working tree)

All raw drop-downs in the P2 files move to the kit. No `ComboBox::`,
`.context_menu(` or `menu_button(` remains under `ui/properties/`.

| File | Lines | Change |
|---|---|---|
| `properties/linking_dressup.rs` | 16, 256-267, 719-742, 853-861 | `combo_param`, `combo_in_row`, `combo_control` deleted. New `pick_param` (a registry row through `choice::pick`). Entry style goes to `choice::pick` with `ENTRY_STYLES`. Max depth of cut mode goes to `DropDown::items`. |
| `properties/feeds_speeds.rs` | 374-375, 1294-1312 | Spindle policy goes to `choice::pick`. The two hover texts below change. |
| `properties/operations/boundary_2d.rs` | 10-40, 89-100, 175-208, 261-289, 343-369, 443-466, 646-669 | Face direction, Pocket pattern, Ordering go to `choice::pick`. Open paths goes to `pick_param` on a bool. Open side (has Flip) is a free `DropDown` in `row.show`. Profile Side and Compensation are `DropDown::in_row(..).show_ui` with `automation::selectable_value` items. Cleanup (4 values) goes to `choice::pick`, which draws a `DropDown`. New consts `ORDERING_HOVER`, `COMPENSATION_HOVER`. |
| `properties/operations/engrave.rs` | 5-49, 86-93 | Trace Compensation to `choice::pick` (const `TRACE_COMPENSATION_HOVER`). Chamfer Side to `pick_param`. |
| `properties/operations/finishing.rs` | 8-10, 46-55, 110-121 | Ramp Direction and Spiral Direction to `choice::pick`. |
| `properties/operations/project.rs` | 9-117 | Surface (dynamic) to `DropDown::in_row(..).show_ui`. Direction, Projection, Side to `choice::pick`. New consts `DIRECTION_HOVER`, `SIDE_HOVER`. |
| `properties/operations/drill.rs` | 6-8, 57-69 | Cycle (4 values) to `choice::pick` with `param_row` and the caller `id_salt`. |
| `properties/operations/surface_3d.rs` | 11-47, 144-154, 243-259, 344-357, 434-443, 546-568, 638-649, 751-760 | Entry style, Ordering, Detector, Scallop Direction, Rest reference to `choice::pick`. Strategy (has the Suggest chip) is a free `DropDown::show_ui`, with the Geodesic item hover kept. Pencil Reference (dynamic) to `DropDown::in_row`. New hover consts. |
| `properties/operations/mod.rs` | 54-56, 258-288, 805-836 | Height reference and Floor from: raw `ComboBox` to free `DropDown::show_ui`. |
| `properties/toolpath_panel/tabs/geometry.rs` | 7, 90-101, 198-210, 295-296, 423-424, 475-529 | Input, Rest source, Boundary, Containment to `DropDown`. Containment keeps its 24-point badge room through `allocate_ui`. |
| `properties/toolpath_panel/tabs/passes.rs` | 16-28, 285-305 | Rest analysis Reference to `DropDown::in_row`. Const `REST_REFERENCE_HOVER`. |
| `properties/tab_badges.rs` | 8, 315-366 | Tool row: raw `ComboBox` to `DropDown::show_ui`. |
| `properties/mod.rs` | 692 | The tool list of the inspector: `summary()` to `label()` (§E7). |
| `properties/model_sim_panels.rs` | 147-182 | "Import as:" `ui.horizontal` + `ui.label` + raw combo to `DropDown::in_row(PropRow::new("Import as"))`. "Custom scale:" raw `DragValue` to `num_in_row(PropRow::new("Custom scale"))`. |
| `ui/feeds/envelope.rs` | 1096-1185 | The earlier agent edit. KEPT (see w3g). |
| `tests/the_inspector_draws_only_kit_rows_w6.rs` | 17-22, 37-38, 115-117 | W6 extension. |

## Renamed labels and texts (before -> after)

- Model panel row labels: "Import as:" -> "Import as"; "Custom scale:" -> "Custom scale" (no colon).
- Speed section hover: "⚡ marks a value that Suggest wrote" -> "An amber lightning mark shows a value that Suggest wrote".
- RPM ceiling hover: "The operator RPM ceiling of the constant-chip strategy" -> "The operator RPM limit of the constant-chip strategy".
- Pocket Cleanup closed text: `format!("{:?}")` (for example "ContourParallelHybrid") -> the option text of `choice::pick`.
- Tool lists (Tool row list, Pencil Reference, rest analysis Reference): `summary()` -> `label()` ("T{n} {name} · {summary}").
- Strategy doc comment: "⚡ hover" -> "Suggest hover".
- Per-item hovers fold into the row hover (a `ChoiceRow` has one hover): Entry style (dressup and 3D Rough), Ordering, Project Direction / Projection / Side, Rest reference. The text stays; only its place moves. The Point caution (`PROJECT_CURVE_POINT_CAUTION`) stays in the Projection row hover.
- Dropped: the dynamic hover `open_paths.label()` on the Open paths row.

## Design deviations

1. Profile Side, Profile Compensation and the Pocket open Side stay `DropDown`, not `choice::pick` (§E3). Side and Compensation have a greyed item (P6.7; `side_on_greys_in_control_p6_7` opens the list and reads the greyed "In Control"). Open Side has the Flip action, and `DropDown::in_row` drops `action_clicked`.
2. The 3D Rough Strategy (2 values) stays a free `DropDown`: the row holds the Suggest chip.
3. **Tool row closed text keeps `short_label()`, not `label()` (§E7 conflict).** With `label()`, w3g goes red: `"T3 Ball Nose Ø6.00 mm (R3.00)" truncates to "T3 Ball Nose Ø6.00 m…"` on every 3D Finish screen. The kit sets the width; the brief forbids a shorter text and a test change. The list and the hover show `label()`. P5 step 3 (delete `short_label`) is blocked until the lead decides.
4. "RPM ceiling" label kept: a rename changes the automation id `rpm_ceiling`, and core `feeds/mod.rs:1093` prints the same words.
5. The DANGER colour of "Choose a tool" text goes: `DropDown` takes `&str`. The row outline is still DANGER.
6. The id salts of Height reference and Floor from change from a tuple to a string (`height_ref_{key}`, `floor_from_{op}`). The automation id does not change (row label).

## W6 extension and injections

- Claim 1: `RAW` gets `"ComboBox::"`, `".context_menu("`, `"menu_button("`. The doc names them and the kit menus.
- Claim 3 is not extended: `setup_panel.rs`, the rail `ui/toolpath_panel.rs` and `sim_op_list.rs` are not P2 files.
- `model_sim_panels.rs` and `properties/mod.rs` are not added to `FILES`: they still hold raw rows outside P2 (`model_sim_panels.rs:386,564-574,593,620`; `mod.rs:1446`).
- Injection 1 (`egui::ComboBox::from_id_salt("x").show_ui(ui, |_| {});` in `operations/drill.rs`): RED, `operations/drill.rs: ``ComboBox::`` 1 times`. Restored with `command cp -f`; `git diff` shows no `ComboBox` in drill.rs.
- Injection 2, my part (`ui.menu_button("x", ..)` and `.context_menu(..)` in `tabs/geometry.rs`): RED, both patterns named. Restored; `git diff` clean of both. The `sim_op_list.rs` part is not mine.
- Green: `test result: ok. 3 passed; 0 failed`.

## Automation totals

`rg -c 'automation::' crates/rs_cam_viz/src` sum: before 214, after 215. No id is removed: each old `automation::combo(ui, "", "", ..)` site becomes a `DropDown` that records through the same call; list items now record through `automation::selectable_value` / `selectable_label`.

## w3g cause and fix

- Cause: `ui/feeds/envelope.rs` `header()`. It drew the caution "⚠ Assumes chips clear, no wear model" on the header row, where it truncated at 340 points.
- Proof: with the HEAD envelope.rs: `test result: FAILED. 0 passed; 1 failed` (6 Pocket / Passes lines, that text). With the agent edit: `test result: ok. 1 passed`. The edit stays. envelope.rs equals the scratch copy of the edit (`cmp`).

## Gates

- W6, `operations_registry_ui05`, `the_geometry_rows_fit_the_inspector_f22`, `side_on_greys_in_control_p6_7`, `the_pocket_open_paths_row_p6_7`, `the_pocket_open_sides_row_opensides`: `ok. 5 passed`, `ok. 3 passed`, `ok. 6 passed`, `ok. 3 passed`, `ok. 2 passed`, `ok. 2 passed`.
- `the_inspector_bad_states_w0`: `test result: ok. 3 passed; 0 failed; ... finished in 138.74s` (after deviation 3; with `label()` it was red).
- `rs_cam_viz --lib`: `test result: ok. 739 passed; 0 failed; 2 ignored`.
- Clippy (full, `-D warnings`): exit 0, no lint. The only note is the known future-incompat note for `nom v3.2.1` and `quick-xml v0.22.0`.
- `rustfmt --edition 2024 --check`: clean on each changed file.

## Breaks

- `combo_param`, `combo_in_row`, `combo_control` are deleted (no shim).
- The choice rows are now segmented rows, not drop-downs: a harness test that clicks the closed text to open a list fails on these rows. The gates above show none.

## Open points

1. §E7 against w3g: the closed Tool box. The kit gives the field about 180 points at 340; `label()` does not fit. Options: a wider field for this row in the kit, a two-line Tool row, or a design change to keep a short label.
2. "RPM ceiling" -> "RPM limit" rename: needs a ruling on the automation id and the core text.
3. `model_sim_panels.rs` still has raw rows in the simulation panels; it is not a W6 file.
4. A `ChoiceRow` that stacks adds height; `the_inspector_text_is_bounded_ic1` was not run (not in the gate list).
