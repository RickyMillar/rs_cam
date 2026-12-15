# Stage 3 P1 report: core op names and picker groups

Date: 2026-12-15. Author: rs-cam-implementer. Status: for the lead. No commit.
Design: `STAGE3_DESIGN.md` §2.4, §3 step 1, §4 (injections 4 and 5), §5.

## What I built

1. `compute/catalog.rs`: the uncommitted `OpGroup` work stays as it was (E3 "keep"). I made no change to it.
2. `compute/catalog/registry.rs`: 16 labels and 3 descriptions changed (lists below). No kind token changed. No stored name changed.
3. `compute/catalog/tests.rs`: `every_op_has_one_picker_group_r2` now also pins:
   - the label list of each group, in `OpGroup::ALL` order, and the label of `AlignmentPinDrill`;
   - the rule "no label in Finishing ends with Finish";
   - the rule "each description of `OperationType::ALL` is one line of at most 60 characters".
4. `FEATURE_CATALOG.md`: the Operation column of the operations table only (15 cells). The prose of the rows keeps the old words.

## Labels (before -> after)

| Op | Before | After |
|---|---|---|
| `Adaptive` | 2D Adaptive | Adaptive 2D |
| `VCarve` | VCarve | V-carve |
| `Inlay` | Inlay pocket (V walls) | Inlay pocket |
| `InlayPlug` | Inlay plug (male) | Inlay plug |
| `DropCutter` | Parallel finish | Parallel |
| `Adaptive3d` | 3D Adaptive | Adaptive 3D |
| `Pencil` | Pencil Finish | Pencil |
| `Scallop` | Scallop Finish | Scallop |
| `UnifiedFinish` | Unified Finish | Unified |
| `SteepShallow` | Steep/Shallow | Steep and shallow |
| `RampFinish` | Ramp Finish | Ramp |
| `SpiralFinish` | Spiral Finish | Spiral |
| `RadialFinish` | Radial Finish | Radial |
| `HorizontalFinish` | Horizontal Finish | Horizontal |
| `ProjectCurve` | Project Curve | Project curve |
| `AlignmentPinDrill` | Pin Drill | Pin drill |

Unchanged: Face, Pocket, Profile, Zigzag, Trace, Drill, Bore, Chamfer, Waterline.

## Descriptions (before -> after)

- Drill: "Drill holes at the drawing's DXF points and circle/arc centres, and circles in SVG drawings (pick targets in the viewport or by layer; refuses when there are none)" -> "Drill holes at drawn points and circle centres".
- Bore: "Mill a circle to its drawn size with a helix (a circle larger than the tool, up to two tool diameters)" -> "Mill a circle to size with a helix".
- Unified: "Bands the surface by true-surface slope and runs waterline/scallop/raster per band" -> "Waterline, scallop or raster by surface slope".

The longest description is now 58 characters (Inlay pocket).

## Label readers (rg)

- No code parses a label back into an op. A project file and the MCP wire read the kind token only.
- The MCP wire WRITES the label as a value: `operation_label` (`app/mcp/diagnostics.rs:118`), `operation_type` (`controller/events/compute.rs:2742`), the add-toolpath name (`app/mcp/commands/selection.rs:2065`). These values change text. No key changes.
- The label feeds the default toolpath name, the CLI op list (`rs_cam_cli/src/run.rs:276`, `:282`), the job label of the compute lane, the "Cannot add X toolpath" toast, and the feeds refusal "X needs a … tool" (`feeds/mod.rs:1663`).
- Stored names in fixtures (`test_job.toml`, `rivmap100.toml`, the wanaka fixtures) keep their text. The Pin drill toolpath name "Pin Drill" comes from `session/pins.rs:685` and `controller/events/pins.rs:626`, not from the label. It does not change.

## Changed test strings (assertions that pin only the old label)

| Site | Old | New |
|---|---|---|
| `crates/rs_cam_viz/src/compute/worker/tests.rs:1492` | `"DropCutter 3 (Parallel finish)"` | `"DropCutter 3 (Parallel)"` |
| `crates/rs_cam_viz/tests/add_toolpath_via_gui_g_guiadd.rs:245` | `"Cannot add Scallop Finish toolpath: import geometry first"` | `"Cannot add Scallop toolpath: import geometry first"` |
| `crates/rs_cam_viz/tests/mcp_toasts_report_outcome_g_mcptoast.rs:317` | `"Scallop Finish needs a ball nose or tapered ball nose tool"` | `"Scallop needs a ball nose or tapered ball nose tool"` |

Not changed: `crates/rs_cam_viz/tests/get_notifications_g_toastread.rs:292`, `:307`. The test types the refusal text itself and checks that the stack keeps it. It does not read the label, so it stays green. The text names the old label; the lead can change it for consistency.

## Stop-rule site (not edited)

- `crates/rs_cam_core/tests/fixtures/feeds_matrix_2026-09-23/matrix_2026-09-23.csv` is the golden file of `the_feeds_matrix_is_the_committed_csv_fm1` (`crates/rs_cam_core/tests/feeds_matrix_instrument_fm1.rs:1911`). The `refusal_text` column holds the op label ("Suggest has no basis for 2D Adaptive …", "Pencil Finish needs a ball nose …"). 338 lines hold an old label.
- The test is now RED: "differences: 332 (committed -> now)". Each printed difference (the first 200) is in the `refusal_text` column.
- The brief forbids a golden edit. The lead decides on a re-bless: `RS_CAM_UPDATE_FEEDS_MATRIX=1 scripts/cargo_lane.sh test -p rs_cam_core -q --test feeds_matrix_instrument_fm1` (the file header gives this command; the sim CSV needs `--features heavy-tests`). The sim CSV `matrix_2026-09-23_sim.csv` holds no old label (rg), so only the pre-simulation CSV moves.

## Injections

| # | Injection | Result |
|---|---|---|
| 4 | `label: "Pencil"` -> `"Pencil Finish"` in `registry.rs` | RED: `tests.rs:572`, the Finishing label list differs |
| 5 | `Chamfer` group `Cuts2d` -> `EngravingInlay` in the `for_each_op!` row | RED: `tests.rs:549`, the Cuts2d kind list differs |

I restored each file with `command cp -f` from a copy outside the repository and checked it with `cmp`. `catalog.rs` is byte-equal to its state before this part.

## Gates

| Gate | Result |
|---|---|
| `--lib every_op_has_one_picker_group_r2` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3020 filtered out` |
| `cargo test -p rs_cam_core -q --lib` | `test result: FAILED. 2998 passed; 8 failed; 15 ignored` — the 8 known reds only (six `adaptive3d::tests`, `column_deviations_pointwise_against_flat_model`, `the_envelope_meets_its_time_budget`) |
| `cargo test -p rs_cam_mcp -q` | `test result: ok. 42 passed; 0 failed` (and `ok. 0 passed`) |
| `cargo test -p rs_cam_cli -q` | 23 binaries, each `test result: ok.`, 130 passed, 0 failed |
| `cargo test -p rs_cam_viz -q --lib` | `test result: ok. 739 passed; 0 failed; 2 ignored` |
| `--test add_toolpath_via_gui_g_guiadd` | `test result: ok. 9 passed; 0 failed` |
| `--test mcp_toasts_report_outcome_g_mcptoast` | `test result: ok. 10 passed; 0 failed` |
| `--test get_notifications_g_toastread` | `test result: ok. 9 passed; 0 failed` |
| core `--test feeds_matrix_instrument_fm1` | `test result: FAILED. 0 passed; 1 failed; 1 ignored` (stop-rule site above) |
| clippy (full line) | clean: exit 0, no lint warning (one future-incompat note for `nom v3.2.1`, `quick-xml v0.22.0`) |
| `rustfmt --edition 2024 --check` | clean on `catalog.rs`, `catalog/registry.rs`, `catalog/tests.rs`, the two viz test files, `compute/worker/tests.rs` |

## Breaks

- The op label text changes on every surface: picker, default toolpath names of new ops, toasts, refusal texts, CLI op list, MCP values `operation_label` and `operation_type`, setup sheet. A script that matches on old label text breaks. The kind token does not change.
- E4 of the design says "No test pins a label string". That is not correct: the four sites above pin it.

## Open points

1. The lead re-blesses (or not) the feeds matrix golden CSV.
2. Prose in other places still uses the old words: `FEATURE_CATALOG.md` row text, `mcp_server.rs` tool descriptions ("3D Adaptive", "Unified Finish"), core messages that type the name by hand (`compute/validate.rs:97` "Project Curve tip …", `finish/horizontal_finish.rs:60`, `compute/execute/finish_3d.rs:517`, `selection/refusal.rs:383`, `viz ui/overlays/registry.rs:571`, `:581`, `shape_diagrams.rs:1372` "Ramp Finish (side view)"). They do not read the label. I did not change them (outside my files).
3. `crates/rs_cam_core/tests/fixtures/agent_smoke_2026-10-20_c3808eb0/cases_agent_smoke.csv:13` holds "for Pin Drill operation" (from `session/compute/params.rs:67`). No test compares this file (rg); it is a record.
