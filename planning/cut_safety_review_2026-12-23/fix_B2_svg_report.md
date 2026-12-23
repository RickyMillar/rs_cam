# Repair 3: an SVG import has +Y up (G-SVGYUP)

State: 2026-12-23. The code is in the tree and is not committed. An SVG imports as a browser shows it. One design point is
open for the lead: the machine time of a job can move, because closed rings start at another point (section "Machine time").

## The rule

`y' = H - y`, in mm, for every SVG, with no option. The turn runs on the control points, before the flatten and the join.
`PathMap::of` in `crates/rs_cam_core/src/io/svg_input.rs` is the one place that turns the page. `page_height_mm` gives `H` by
the first rule that applies:

1. With a viewBox: the viewport height, when it is absolute.
2. With no viewBox: the declared `height`, when it is absolute.
3. Else the page height that usvg resolves, in px (for example a height in `em`).

A file with no viewBox and a missing or `%` `width` or `height` has no page in usvg 0.47.0 (`resolve_svg_size`). usvg takes
the box of the drawing, from (0, 0) to its right and lowest point. So a file that states no height has its lowest point at
y = 0.

A 1:1 file gets no scale noise. The turn is one f64 subtraction. I deleted the identity shortcut in `Affine::apply`, because
no map is the identity now.

## Rings and open paths

- A closed ring goes back to CCW after the turn (`ensure_winding`), and a hole follows its rule as before. The first point
  of the ring becomes the last one. The DXF door does the same for a clockwise ring.
- A circle stays a `Circle` with the same diameter.
- An open path keeps its order of points. The code for Left and Right of an open Trace, and for the left and right
  extension of a Pocket, does not change. Both follow the direction of travel. Before, Left lay on the right side of the
  picture. Now Left is the left in the picture and in the wood.
- A closed Trace has a CCW ring before and after, so Left stays the inside.

## Sentry and injections

`crates/rs_cam_core/tests/an_svg_reads_as_the_picture_g_svgyup.rs` has 2 tests. The first one compares 11 kinds of page with
the DXF door (loop, circle, open path). The second one covers a page in `em`.

| State of the code | Result |
|---|---|
| Before the change | 2 failed: signed area -2700 where the picture has +2700, points 55 to 80 mm away |
| Injection 1: no turn | 2 failed, same numbers |
| Injection 2: the turn is on X | 2 failed: the sign is correct, points 89 to 118 mm away |
| Injection 3: the turn only with a viewBox | 1 failed: the four pages with no viewBox |
| The change | 2 passed |

I restored the source after each injection and compared it byte for byte.

## Changed expected values

Each new value follows from `y' = H - y`. No change needed a different explanation.

| File | Old | New | Calculation |
|---|---|---|---|
| `src/io/svg_input.rs`, slice row | [0, 0, 100, 100] | [0, -50, 100, 50] | H = 50: 50 - 100, 50 - 0 |
| `src/io/svg_input.rs`, circle in a rect | centre y 30 | 50 | H = 80: 80 - 30 |
| `tests/import_reports_joins_and_open_shapes_p4_8.rs`, row 3 | origin (0, 0) | (0, 36.771) | 50 - 50 x 25.4/96 |
| same, row 4 | origin (10, 5) | (10, -55) | 50 - 105 |
| same, circle end | y 37.321 | 62.679 | 100 - 37.321 |
| `tests/drill_no_targets_refuses_g_drillcentroid.rs` | hole at (40, 30) | (40, 50) | H = 80: 80 - 30 |
| `tests/fixtures/selection_p2_1/bridges_before_p2_1.txt` | 6 hashes | 6 hashes | below |

The header of the hash file says "Do not re-bless", so I state the reason here. The hashes hold the point lists of
`demo_pocket`, `demo_star` and `groups`, in mm and in inches. A hash cannot show a formula. So I wrote the point lists of both
versions and compared them: new = old under `y' = H - y`, closed rings reversed, open paths in order. The largest
difference is 3.6e-15 mm (mm) and 6.8e-13 mm (inches). `square.svg` keeps its hashes. The file header has a note.

## Doors, draw places and writers

No other file needed a change.

| Kind | Places | Result |
|---|---|---|
| Doors | CLI job file, GUI import, reload, relink, rescale, project load, MCP `import_model`, web upload | all go through `io::load_model_file`, the only product caller of `load_svg` |
| Draw | egui (`app/gpu_upload/drawing.rs`), browser (`web/src/view/drawing.ts`, `web/src/setup/Plan.tsx`, `web/bulk.rs`), run book (`export/runbook/svg.rs`) | all draw +Y up |
| No drawing | the import dialog shows text only | nothing to correct |
| SVG writers | `export/viz.rs`, `maps/tier_islands.rs`, `finish/finish_planner.rs`, `adaptive/mod.rs` | all turn Y correctly; not changed |
| Workarounds | search in `crates`, `web`, `scripts` | none; each "mirror" is the Bottom setup or another subject |

I read the draw code. I did not start the GUI or the browser, so there is no screenshot.

## Cut check

`rs_cam_cli job`, an L shape, the same operation on an SVG and on the equal DXF:

| Pair | Largest difference of the motion |
|---|---|
| Profile, SVG in mm and DXF | 0.0 mm over 426 pieces; the text is equal |
| Pocket, SVG in mm and DXF | 0.0 mm over 306 pieces; the text is equal |
| Profile, SVG in px and DXF | 0.0 mm; the text differs only in `J-0.000` and `J0.000` |
| Pocket, SVG in px and DXF | 0.326 mm, in one ramp entry (2 of 99 lines); all other lines are equal |

The text is also equal for a clockwise and for a counter-clockwise L, with Profile and with Pocket.

## Machine time

`rs_cam_cli nc-time`, 6 drawings x 4 operations. "Before" is a build of this tree with the turn off, so the engine is the
same in all columns.

| | Before | Now | Variant "keep the first point" |
|---|---|---|---|
| Sum of 24 jobs | 3780 s | 3783 s | 3768 s |
| Pocket, `demo_pocket` | 166 s | **187 s** | 166 s |
| Adaptive, `demo_star` | 399 s | **444 s** | 445 s |
| Adaptive, L | 238 s | 197 s | 197 s |
| Adaptive, `demo_pocket` | 423 s | 405 s | 403 s |
| Adaptive, letters | 394 s | 409 s | 409 s |
| Adaptive, `groups` | 827 s | 817 s | 816 s |
| Trace, `groups` | 106 s | 100 s | 107 s |

The other 17 jobs move by 2 s or less. **The condition "the same machine time" does not hold for each job.** The sum is equal within
0.1 %, but two jobs are 21 s and 45 s slower. The repair adds no motion of its own. The causes are in the operations:

- Pocket: the time depends on the first point of a ring. I gave the same geometry as a DXF with other first points. The time
  is then 165 s or 187 s. The slow case has 4 straight plunges and a feed down to 541 mm/min; the fast one has 2 and
  1414 mm/min.
- Adaptive: the time depends on the direction of the drawing and on the first point. A DXF of the star, correct side up,
  takes 438 to 447 s. The mirrored star takes 399 to 468 s. The binary from before and the binary of now give equal times
  for each DXF.

I did not build "keep the first point" into the door. It returns the Pocket to 166 s. But a clockwise SVG ring then starts
at another point than the same DXF ring, and the G-code of the two is not equal. That breaks the cut check. The better repair is in
the Pocket: its entry must not depend on the first point of the ring.

## Tests

| Run | Result |
|---|---|
| Sentry `an_svg_reads_as_the_picture_g_svgyup` | ok, 2 passed |
| `import_reports_joins_and_open_shapes_p4_8`, `every_import_door_gives_items_p2_1` (feature `step`), `drill_no_targets_refuses_g_drillcentroid` | ok, after the changed values |
| Core, 64 integration programs (the `io` and `selection` sentries, the tests in `refute_B.md`, each test that names an SVG) | 62 ok; the 2 others are below |
| Core, 17 programs in a second run (11 were not in the first run) | 16 ok; the other one is below |
| Core `--lib`, filters `io::`, `selection`, `polygon`, `p4_5`, `p4_9`, `trace_path` | ok, 236 passed |
| `rs_cam_viz --lib` | ok, 778 passed, 3 ignored |
| viz: `model_refresh_carries_targets`, `model_refresh_invalidates_results`, `load_requests_only_25d_regen`, `one_depth_caution`, `depth_beyond_stock_cautions` | ok, 30 passed |
| `rs_cam_cli` | ok, 23 programs, 0 failed |
| `rs_cam_mcp` | ok, 43 passed |
| Full clippy with `-D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |

Red tests:

| Test | Status |
|---|---|
| `drill_no_targets_refuses_g_drillcentroid::an_svg_circle_drills_at_its_centre_and_the_outline_does_not` | caused by this change, explained by the formula, value changed, now ok |
| `perf_golden_sim_metrics::sim_metrics_match_golden` and `sim_metrics_3d_match_golden` | in `reds.json`; the test makes its shapes in code and reads no SVG file |
| `simulation_issue_channel_m1::engagement_is_unmeasurable_below_the_fresh_material_floor` | in `reds.json`; it reads `demo_pocket.svg`, and it fails at the same line with the same numbers as in the gate report (line 444, 0 against 1) |

Not run: another session asked for no heavy test, so I stopped my first run. These 10 programs did not finish. They only write an SVG
or make a shape in code; none reads an SVG file: `retract_intent_move_type_census_w6`, `scallop_solo_vs_unified_s1`,
`spiral_finish_compact_c1`, `thin_organic_island_widths`, `unified_topo_dump_e3`, `valley_branch_falsifier_h1`,
`valley_prize_census_h0`, `vcarve_lift_bridge_b1`, `wanaka_z_layer_render`, `whole_board_spiral_ledger_g1`. I did not run
the core full gate.

## Breaks

- Every SVG drawing turns over at its next import, reload or project load. There is no migration.
- Item picks, drawing edits, hand tabs, boundaries and stated Y positions of a saved project do not turn. They can be lost or
  point at another place, unless the drawing is symmetric about the middle of its page.
- An open Trace or a Pocket extension with a side that a person picked by eye now lies on the other side of the shape.
- In this repository these projects turn: `test_data/ux_2d_pocket.toml`, `ux_2d_pocket_mdf.toml`,
  `ux_2d_pocket_softwood.toml`, `ux_2d_star.toml`, `ux_3d_terrain.toml`, `fixtures/demo_job.toml` and
  `fixtures/debug_adaptive/job.toml`.
- A saved G-code file does not change. Generate and export again before a cut.

## Docs

`FEATURE_CATALOG.md` has the rule, the rule for `H`, the break and the sentry. `io/CLAUDE.md` has the rule and the sentry
(3902 bytes). The module doc of `svg_input.rs` has the full rule.

## Open points

1. The lead decides if the time of the Pocket and of the Adaptive on the first ring point becomes a queue row.
2. The px page has f32 noise from usvg. It moves one Pocket ramp entry by 0.326 mm in X and 0.24 mm in Z. I did not trace it further.
3. My tool list has no advisor, so I did not call one.
