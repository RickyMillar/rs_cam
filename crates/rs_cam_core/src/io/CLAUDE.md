# `io/` — the import doors and the TOML libraries

Every door that reads a file. The entry point is `io::load_model_file`.

## Files
- `mod.rs` — import helpers, size guard, `brep_items` (the STEP door: `brep_face_items` faces first, signed normal from the triangles, then
  `brep_items.rs` `brep_edge_items`: up-face rings, horizontal edge runs, round rims, corners, each `Item::at_z`, UX-7; R-C: each ring, chain, rim and up face gets `ModelEdge` from the triangle of the other face at each segment, `FaceFacts::side_of`; R-B: `mark_holes` gives each rim (convex top, material outside) its `HoleDepth` to the nearest lower coaxial circle (marked `Floor`) or to the model bottom (through); lib `a_rim_holds_its_hole_depth_rb`), `default_import_units`. R-A: `model_from_geometry` appends the part outline (`selection::part_outline_item`) LAST on every mesh model (STEP, STL).
  `import_options.rs` — `ImportOptions` (saved), `ImportReport` (not saved), `DrawingImport`.
- `dxf_input.rs` — DXF entities to items, one per entity with its layer (a circle is ONE item); the
  open pieces join through `selection::join`. `svg_input.rs` — SVG paths to items; layer = id of the
  nearest `<g>`; subpaths join; `SVG_DEFAULT_UNITS`, `svg_declared_size`.
- `step_input.rs` — STEP import through the `truck` crate. A closed shell that winds inward is reversed once (`orient_shell_outward`).
  Face loops walk in a fixed order, the largest first (the outer ring), so a re-import gives the same keys (UX-7).
- `tool_library.rs`, `machine_library.rs` — the TOML catalogues (`crate::settings::paths`); a tool catalogue takes the K3 fact forms (`{ stated = .. }`, `{ catalogue = .., source = .. }`, `{ estimated = .., basis = .. }`, `centre_cutting = { stated = "no", centre_core_diameter_mm = .., blade_protrusion_mm = .. }`; an absent key is `Unknown`); `load_from` refuses a bare fact and the old key `non_centre_cutting` (`ToolLibraryError::ToolFacts`, one text for every key); `dedupe_key` ignores the kind of a fact; a machine file reads through `machine::MachineProfileWire` (P11c: `class` required, an industrial table with no `[rigidity]` refuses); `named_toml_library.rs` — their directory code.

## Invariants
- An import states its units and its `ImportOptions`. A reload, rescale and relink pass both.
- File units: DXF after `$INSUNITS`; SVG in mm at its declared size, after every transform (CSS units,
  96 px = 25.4 mm; no unit is px), +Y up: `y' = H - y`, only in `PathMap::of`. The join tolerance, the edit ledger and the flatten
  tolerance use the file units; the user scale comes after.
- The project door replays the edit ledger after the import door, on the bound items
  (`LoadedModel::with_drawing_edits`).
- A model path is stored as written and resolved on load. A rebind goes through the session command.
- A drill target picked from a DXF resolves in the setup frame. A pick that
  stales must refuse, not guess.
- No door runs `detect_containment` (P2.1); `ItemSet::scaled` keeps nesting.
- Every importer refuses a file over `MAX_IMPORT_FILE_SIZE` before the parser
  reads it (`file_size_over_limit`).

## Sentries
- `cargo test -p rs_cam_core -q --features step --test step_import --test every_import_door_gives_items_p2_1 --test a_step_shell_faces_out_at_import_p3_4`
- `cargo test -p rs_cam_core -q --test every_import_door_refuses_an_oversized_file_edg03 --test an_svg_reads_as_the_picture_g_svgyup`
- `cargo test -p rs_cam_core -q --test step_project_load --test model_units_survive_reload_g_unitsreload`
- `cargo test -p rs_cam_core -q --test import_reports_joins_and_open_shapes_p4_8 --test drawing_edits_replay_on_reimport_p4_9`
- `cargo test -p rs_cam_core -q --test drill_picks_resolve_to_targets_g_drillpickstale --test model_path_round_trip_g_modelrelink`

## Do not
- Do not add a second project-file loader. Core refuses `format_version` that
  is not 3.
