# GUI fix plan Stage 4, agent D: part P5 (Setup panel Delete, one inspector width)

HEAD at start: `1f4d0d8e5`. The agent did not commit.

## What changed

- `crates/rs_cam_viz/src/ui/properties/setup.rs`: the "Delete setup…"
  button, the `setup_count` parameter and the unfulfilled
  `#[expect(clippy::too_many_arguments)]` are deleted. `draw` has 7
  arguments. The doc names the rail row menu as the one Delete control.
- `crates/rs_cam_viz/src/ui/properties/mod.rs`: the one caller does not
  compute or pass `setup_count`.
- `crates/rs_cam_viz/src/app.rs`:
  - New `pub const INSPECTOR_DEFAULT_WIDTH: f32 = 340.0` beside
    `SIDE_PANEL_MAX_WIDTH`. Source: the R4 operator ruling comment (it was at
    the Toolpaths right panel; the const doc now holds it) and ruling L1.
  - New `pub const RAIL_DEFAULT_WIDTH: f32 = 240.0`. It names the present
    literal of the three left rails (`setup_tree`, `toolpath_tree`,
    `sim_op_list`). No value change (L6).
  - The Setup and the Toolpaths right panels use ONE id `"inspector"` and
    `INSPECTOR_DEFAULT_WIDTH`. The Setup inspector goes from 280 to 340.
  - The Simulation right panel is not touched (Stage 7). The bottom panel
    `.max_size(240.0)` of `sim_transport` is a height, not a rail width; it
    is not touched.
  - rustfmt put the three rail calls in the multi-line call form.

## Breaks

- Panel ids `setup_properties` and `toolpath_properties` are gone. The new
  id is `inspector`.
- The Setup inspector default width is 340 (was 280).
- `properties::setup::draw` has no `setup_count` parameter.
- The setup inspector has no Delete control. The rail row menu
  ("Delete setup…", `setup_row_menu`) is the one route.

## The stored width

egui keeps a panel width per panel id in `Memory`. After this change both
workspaces read and write the one entry under `"inspector"`. A width that the
operator dragged before the change is under the old ids. The new id does not
read it, so the inspector opens once at 340 in both workspaces. A drag after
the change holds in Setup and in Toolpaths.

The app does not write panel state to disk. `eframe` is built with
`features = ["wgpu"]` (`crates/rs_cam_viz/Cargo.toml:15`) and the default
features of eframe 0.36.2 do not hold `persistence`. `Cargo.lock` holds no
`ron`. A search of `src/` for `persist`, `eframe::Storage` and `fn save(`
finds no egui memory store. So no old stored entry is left behind: the
stored widths live only in the running process, and a restart clears them.

## ic1 table (Setup-side panels, now at `INSPECTOR_DEFAULT_WIDTH`)

The cap IS the measure, no margin.

| Panel | Old cap (at 280) | New measure (at 340) | New cap | Reason |
|---|---|---|---|---|
| Stock | 16 | 16 | 16 | no change |
| Setup | 18 | 17 | 17 | the "Delete setup…" row is gone |
| Tool | 17 | 17 | 17 | no change |
| Post | 6 | 6 | 6 | no change |
| Machine | 17 | 17 | 17 | no change |
| Model 2D | 4 | 4 | 4 | no change |
| Model 3D | 11 | 11 | 11 | no change |

No cap rose. Each panel has 0.0 excess width and no multi-line text.

## Test edits

- `setup_deletion_routes_wp28.rs`: the first test is now
  `the_setup_inspector_has_no_delete_control_s4`. Anchor:
  `ui.heading("Setup Properties")` in `pub fn draw(`. The comment-stripped
  file holds no `RequestRemoveSetup`, `RemoveSetup` or `Delete setup`. The
  rail row menu test stays. File doc: one route.
- `every_side_panel_fits_its_width_g_panelfit.rs`: `WIDTHS` reads
  `[RAIL_DEFAULT_WIDTH, INSPECTOR_DEFAULT_WIDTH, SIM_DIAGNOSTICS_DEFAULT_WIDTH]`
  (280 is gone: no panel has it). The case list has 5 panels; one
  `"inspector"` case replaces the two old ids. New arm 4
  `setup_and_toolpaths_share_one_inspector_s4` (source scan of
  `draw_setup_layout` and `draw_toolpath_layout`, comments stripped): each
  layout draws exactly 2 side panels (non-vacuity); the left one reads
  `RAIL_DEFAULT_WIDTH`; the right one has the id `"inspector"` and reads
  `INSPECTOR_DEFAULT_WIDTH`; `app.rs` names no `"setup_properties"` and no
  `"toolpath_properties"`. A literal `280.0` in a layout fails the width
  check.
- `the_inspector_text_is_bounded_ic1.rs`: `PANEL_WIDTH` and
  `SETUP_PANEL_WIDTH` are deleted; each use reads `INSPECTOR_DEFAULT_WIDTH`
  from `rs_cam_viz::app`. Setup cap 18 → 17 (table above).
- `pin_section_fixes_in_place_r2.rs`: `PANEL_WIDTH` deleted; the R5b
  widths `[240.0, 280.0]` → `[RAIL_DEFAULT_WIDTH, INSPECTOR_DEFAULT_WIDTH]`;
  the id `"setup_properties"` → `"inspector"`.
- `the_geometry_rows_fit_the_inspector_f22.rs`: `PANEL_WIDTH` deleted, reads
  `INSPECTOR_DEFAULT_WIDTH`; id `"toolpath_properties"` → `"inspector"`.
- `inspector_width_is_tab_independent_up4.rs`: `PANEL_WIDTH` and
  `PANEL_MAX_WIDTH` deleted, read `INSPECTOR_DEFAULT_WIDTH` and
  `SIDE_PANEL_MAX_WIDTH`; harness id `"ur1_toolpath_properties"` →
  `"inspector"`.

## Injections (each restored with `command cp -f`, checked with `cmp`)

| # | Injection | Result |
|---|---|---|
| 1 | Put back a `"Delete setup…"` button that sends `RequestRemoveSetup` in `setup.rs` | wp28 `the_setup_inspector_has_no_delete_control_s4` red: "holds `RequestRemoveSetup`" |
| 6 | Setup layout id back to `"setup_properties"` | panelfit arm 4 red: "the inspector panel id is not the one shared id" |
| 6b | Setup inspector width back to `280.0` | panelfit arm 4 red: "does not read its width from the const" |

## Gates

All runs come after the last code edit and after rustfmt. All runs use
`scripts/cargo_lane.sh`, `-j 4`, `--test-threads 2`.

One batch of 23 test files: exit 0, 23 `test result: ok` lines, 0 failed.
The files: setup_deletion_routes_wp28,
every_side_panel_fits_its_width_g_panelfit, the_inspector_text_is_bounded_ic1,
pin_section_fixes_in_place_r2, the_geometry_rows_fit_the_inspector_f22,
inspector_width_is_tab_independent_up4, rail_row_menus_stage2,
the_setup_rail_rows_are_one_shape_s4, the_machine_list_is_one_list_s4,
the_tool_saves_to_a_catalog_list_s4, the_head_and_shoe_rows_fit_the_rail_h2,
the_machine_panel_names_the_rigidity_class_p11c, the_inspector_bad_states_w0,
the_sim_inspector_is_tabbed_ic3, component_contracts_up2,
the_work_is_framed_in_the_free_area_e6, mcp_wire_surface_pin, and the
grep hits that read the changed sources: overlays_registry,
the_inspector_nests_once_dc5, every_object_has_one_eye_e6,
the_toolpath_card_is_five_elements_dc1,
egui_draw_sites_write_through_commands_wp6, panels_read_the_token_module_up1.
The `test result:` lines (cargo `-q` does not name the binary):

```
ok. 27 passed  | ok. 5 passed  | ok. 6 passed  | ok. 5 passed; 2 ignored
ok. 7 passed   | ok. 2 passed  | ok. 32 passed | ok. 10 passed
ok. 4 passed   | ok. 7 passed  | ok. 3 passed  | ok. 6 passed
ok. 4 passed   | ok. 3 passed  | ok. 5 passed  | ok. 7 passed
ok. 3 passed   | ok. 2 passed  | ok. 5 passed  | ok. 6 passed
ok. 5 passed   | ok. 6 passed  | ok. 3 passed
```

- `cargo test -p rs_cam_viz -q --lib`, run 1: `timeout 300` stopped it
  (exit 124). The known flake
  `with_no_settings_the_budget_is_half_of_the_system_memory` ran over 60 s
  at 710/751. Run 2: `test result: ok. 749 passed; 0 failed; 2 ignored`.
- `clippy -p rs_cam_viz -p rs_cam_mcp --all-targets -- -D warnings`: exit 0.
  The only warning is the future-incompat note for `nom v3.2.1` and
  `quick-xml v0.22.0` (not this change).
- `rustfmt --edition 2024 --check` on the 9 changed files: clean.

## Deviations

- Proof 2 is arm 4 in panelfit, not a new file. `RsCamApp` needs an
  `eframe::CreationContext`, so a source scan is the form. The panelfit
  file already holds `code_only` and `function_range`.
- The id `"inspector"` stays a string literal in the two layouts. The brief
  gives two consts only. The tests name the id as a literal.
- Both consts stay in `app.rs`; they are `pub`, so the tests import them
  from `rs_cam_viz::app`. No const moved.
- The ic1 const `RAIL_WIDTH = 240.0` stays: it is the narrow render of the
  toolpath tabs, not the Setup or the Toolpaths inspector.

## Open points

- About 25 other viz test files keep their own `PANEL_WIDTH` copy of 280 or
  340 for an inspector harness (for example
  `the_inspector_nests_once_dc5.rs`, `the_feeds_memo_fills_on_every_tab_w3i.rs`,
  `inspector_bad_states/mod.rs`, `every_object_has_one_eye_e6.rs`
  `INSPECTOR_WIDTH`). They do not read `app.rs` and my change cannot move
  them. A 280 → 340 change moves their measurement, so it is not a
  mechanical edit. I did not edit them. The lead decides on a later pass.
- Capture of design §3 P5 step 3 (Setup and Toolpaths, 1400 × 700, same right
  edge x) is not done: the agent does not start the GUI.

## Lead closure (2026-12-16)

- Reviewed by path. Lead gates: 104 viz test files green, viz `--lib`
  749 passed, clippy on viz and mcp clean, release build from this tree.
- Captures at 1400 × 700: `s4_d_setup_machine_340.png` (the Machine box
  reads "Generic Wood Router", the Rigidity label "Adaptive stepover",
  the Jerk limit value whole), `s4_d_setup_tool_340.png` (the save list
  face reads "Choose a catalog…"). The inspector edge is at x = 1060 in
  Setup, as in Toolpaths (`s6_p7_toolpaths.png`).
- Open: about 18 viz tests draw an inspector panel in a harness at their
  own 280. They are behaviour tests, not pins of the app panel width.
- Lead finding from the captures, fixed in its own commit: a look at the
  Machine panel or the Post panel marked the project "Modified" and left
  an empty undo step (`flush_machine_snapshot`, `flush_post_snapshot`).
  The fault is older than Stage 4.
