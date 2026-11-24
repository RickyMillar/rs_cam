# `export/` — output that is not G-code

The preview, the fingerprint diff, the G-code validator and the run book. The
entry point `export::mod` declares each surface as a module and re-exports nothing.

## Files

- `mod.rs` — the facade. `viz.rs` — the SVG and HTML preview output.
- `ribbon.rs` — the toolpath ribbon mesh and the per-vertex colour ramps.
- `material_colour.rs` — S5: `MaterialPalette`, the colour of a stock material.
- `fingerprint.rs` — fingerprints, diffs, the 6-view composite. `raster.rs` — THE CPU triangle rasterizer and box filter (composite and run book).
- `gcode_validator.rs` — the G-code invariant validator.
- `artifact_io.rs` — one home for the files core writes: the JSON dumps, the run book files.
- `runbook/` — the run book beside a cut file (`planning/runbook_2026-11-23/DESIGN.md`): `runbook/mod.rs` data and `build`,
  `runbook/{frame,scene,render,svg,html,split,collet}.rs` (program frame, scenes, PNG, SVG, page, split per tool, the collet lines of a tool card).

## Invariants

- The datum rule for Z zero lives in `../gcode/CLAUDE.md`.
- The validator reads emitted bytes, not the plan. F214: `supports_m6`, `no_canned_cycles` come from the post data.
- The 6-view composite keeps one camera: `StockConfig::origin`, one scale, one polar handedness.
- Colour lives here, not in the core model. `ribbon.rs` reads one classifier,
  `AnnotatedToolpath::classify_span_path`, so a PNG and the GUI viewport
  stratify the same way (X-1).

## Sentries

- `cargo test -p rs_cam_core -q --features test-support --test composite_render_convention`
- `... --features test-support --test composite_depth_per_pixel_f11` and
  `--test stock_mesh_faces_outward_f1` (stock mesh normals point out; lit panels)
- `cargo test -p rs_cam_core -q --test gcode_validator_baseline --test gcode_validator_reads_the_emission_frame_r11`
- `cargo test -p rs_cam_core -q --features test-support --test param_sweep`
- `cargo test -p rs_cam_core -q --test exporter_span_classifier_x1`
- `... --test a_run_book_lists_every_setup_and_tool_change_runbook` and `--lib runbook`

## Do not

- Do not write an artifact from another module. Route it through `artifact_io.rs`.
- Do not build an artifact in memory (`to_vec_pretty`, `to_string_pretty`):
  a cut trace is GBs of JSON. `artifact_io` streams (G-SIMMEM).
