# Stage 1, item 1b: G-KEEPOUT report (2026-12-15)

Scope: `FIX_PLAN.md` Stage 1, item 1b. The obstacle keep-out leaves the
machining boundary AFTER the offsets, by a true polygon difference. The
implementer made no commit. A previous agent stopped part way; this report
covers its edits and the finish. No advisor tool was in the session, so the
plan had no advisor review.

## The rule

`geometry::boundary::machinable_area(outlines, containment, tool_radius,
keep_outs)` is the one owner. The input outlines carry the user offset and
no keep-out. The function:

1. applies the containment offset to each outline (`effective_boundary_reported`);
2. grows each keep-out by `keep_out_tool_term` (`Inside`: the tool radius;
   `Center`, `Outside`: 0);
3. subtracts the grown keep-outs by `Polygon2::difference` (`subtract_keepouts`).

A keep-out across the edge cuts a notch. A keep-out across the whole area
splits it. With no keep-out the result is the containment offset, point for
point.

## Changes per file (line ranges in the working tree)

| File | Lines | Change |
|---|---|---|
| `crates/rs_cam_core/src/geometry/boundary.rs` | 320-450 | `subtract_keepouts(areas, keep_outs) -> Option<Vec<Polygon2>>` (true difference), `keep_out_tool_term`, `keep_worse_failure`, `machinable_area`. |
| same | 1940-2040 | Unit tests: `subtract_keepouts_cuts_holes`, `_with_none_that_meets_is_none`, `_notches_splits_and_covers_g_keepout`, `machinable_area_with_no_keep_out_is_the_containment_offset_g_keepout`, `machinable_area_keeps_the_keep_out_and_its_tool_term_g_keepout`. The old `subtract_keepouts_adds_holes`, `_multiple`, `_empty_is_noop` go. |
| `crates/rs_cam_core/src/geometry/region_set.rs` | 113-130, 199-225 | `RegionSet::processed(offset)`: the keep-out parameter goes. Tests follow. |
| `crates/rs_cam_core/src/compute/execute/territory.rs` | 41-46, 139, 402-490 | The private `subtract_footprints` goes; the regions, the area outlines and the centre call `subtract_keepouts`. New `outline_less_footprints` (474) for the planner outline: one piece replaces the outline; a split or a cover keeps the whole outline (the pre-clear is an optimisation; the centre and the clip keep the tool out). Module and field docs. |
| `crates/rs_cam_core/src/session/compute/generation.rs` | 305-436 | The pre-boundary arms call `processed(offset)`; `resolve_containment_polygon` loses its keep-out argument. |
| same | 1063-1145 | `resolve_containment_polygon`: no keep-out subtraction before the user offset. G-KEEPOUT doc paragraph. |
| same | 1284-1350 | `clip_containment` calls the new `containment_outlines` (user offset only), then `machinable_area`. The single path and the region path share it. |
| same | 1513-1565 | `boundary_collapse_of`: after a collapse, it builds the set with no keep-out. When that set has area, it names each obstacle whose footprint meets it. |
| same | 1746-1760 | New `pub(crate) fn tool_containment(BoundaryContainment) -> ToolContainment`. |
| same | 1896-1940 | `BoundaryCollapse.obstacles: Vec<String>`; `message()` names them first (text below). Doc updates at 1216, 1359, 1649, 1685. |
| `crates/rs_cam_core/src/session/compute.rs` | 101-110, 148-178, 292 | `boundary_centre` calls `machinable_area` with the same sources, radius and keep-outs as the clip. Field docs. |
| `crates/rs_cam_core/tests/an_obstacle_keep_out_is_cut_after_the_boundary_offset_g_keepout.rs` | new, 700 lines | 8 tests and 1 evidence test (below). |

The refusal text with an obstacle:

> '{op}' cannot keep to its {source} machining boundary: the obstacle
> keep-out of 'Obstacle 1' removes all of the boundary area that is left
> with {containment} containment, a {tool} mm tool and a {offset} mm
> boundary offset. Refusing generation: ... Move, shrink or disable
> 'Obstacle 1', or use a smaller tool, more boundary offset, or another
> containment.

With no obstacle in the cause, the old text is unchanged.

## Breaks

- `RegionSet::processed(&self, offset)`: the `keep_outs` parameter goes.
- `subtract_keepouts(areas: &[Polygon2], keep_outs: &[Polygon2]) -> Option<Vec<Polygon2>>`:
  new signature (was one polygon in, one polygon with raw holes out).
- `ProjectSession::resolve_containment_polygon`: the `keep_out_footprints` parameter goes.
- `BoundaryCollapse` has a new public field `obstacles`.

## Behaviour changes

- `pre_boundary`, `pre_boundary_regions` and the polygon of
  `resolve_containment_polygon` carry no keep-out. The territory resolver
  removes the obstacles from the planner outline, the regions and the
  centre; the clip removes them through `machinable_area`.
- `boundary_centre` (the territory centre) removes the keep-outs after the
  containment offset. It equals the clip set.
- `Outside` containment no longer shrinks a keep-out by the tool radius.
- An outward user offset no longer shrinks a keep-out.

## Proofs

1. Emitted motion, no cut in the keep-out:
   - (a) `a_keep_out_inside_the_boundary_keeps_its_size_for_every_offset_g_keepout`:
     the session clip, `Center`, `Inside` and `Outside`, user offset -4, 0
     and +4. No cut point is inside the keep-out grown by the tool term
     (tolerance `FlattenPolicy::UNTOLERANCED_MM`).
   - (b) end to end on generated 3D Finish motion:
     `the_default_3d_boundary_keeps_the_tool_centre_out_of_a_keep_out_g_keepout`,
     `inside_containment_keeps_the_whole_tool_out_of_a_keep_out_g_keepout`,
     `a_tall_clamp_inside_the_default_3d_boundary_keeps_the_tool_out_g_keepout`,
     `a_clamp_across_the_boundary_edge_cuts_a_notch_and_does_not_refuse_g_keepout`.
   - (c) `a_keep_out_across_the_boundary_edge_cuts_a_notch_g_keepout`,
     `a_keep_out_that_splits_the_boundary_keeps_every_part_g_keepout`.
2. Fixture `~/.cache/rs_cam_simperf/obst/dome_job_obstacle.toml`,
   toolpath 0 (evidence test
   `the_stage1ab_fixture_generates_and_keeps_out_of_the_keep_out_g_keepout`,
   `-- --ignored --nocapture`). It generates (1705 moves). Numbers (mm²):

   | Quantity | stage1ab_report.md | Now |
   |---|---|---|
   | Outline, polygon / grid | 1619.88 / 1619.9 | 1619.88 / 1619.9 |
   | Footprint | 749.25 | 749.25 |
   | Grown outline, grid | 2695.2 | 2695.2 |
   | Machinable area, grid | 1946.9 (expected) | 1946.9 |
   | Machinable area, polygon | - | 1945.97 (1 piece, 1 hole) |

   The closest fed point (89180 samples, arcs at 64 points) is 3.002 mm
   from the raw box; the clearance is 3.000 mm.
3. `a_keep_out_over_the_whole_boundary_refuses_and_names_the_obstacle_g_keepout`:
   the refusal names `'Fixture plate'`.
4. `machinable_area_with_no_keep_out_is_the_containment_offset_g_keepout`
   (lib): exterior and holes equal, point for point, for each containment.
5. No pin or golden moved because of this change (see "Reds that are not
   mine").

## Injections (each restored with `command cp -f` from a copy)

| Injection | Red tests |
|---|---|
| 1. `machinable_area` subtracts the raw keep-outs before the containment offset | (a): `Outside` -4, 0, +4: a cut point 3.000 mm inside the keep-out |
| 2. `keep_out_tool_term` gives 0 for `Inside` | (a): `Inside` -4, 0, +4, 3.000 mm in; (b) `inside_containment_...`: 2.997 mm in |
| 3. `boundary_collapse_of` names no obstacle | (d): the old text, no `'Fixture plate'` |
| 4. `subtract_keepouts` adds a raw hole (the old geometry) | (c) notch: a cut 8.000 mm outside the stock; (c) split: a cut 5.000 mm inside the keep-out; (d) a zero-move failure, no refusal |

Injections 2 and 3 ran in one build; they hit different tests.

One test fix: the split test asked for a cut segment with both ends past
x = 6 on the right. The right cut runs from x 5 to 32, so the check was
wrong. Each side now asks for a cut that reaches past 6 mm; the keep-out
check holds the inside.

## Gates

| Gate | Result |
|---|---|
| `--test an_obstacle_keep_out_is_cut_after_the_boundary_offset_g_keepout` | ok. 8 passed; 0 failed; 1 ignored |
| the same, `-- --ignored the_stage1ab_fixture` | ok. 1 passed |
| geometry sentries: `boundary_clip_escape_f1`, `silhouette_boundary_has_no_holes_r1`, `skipped_boundary_offset_f8`, `monotone_cell_decomposition_c2`, `nn_order_scaling_g5_g6`, `thin_organic_island_widths` | ok |
| obstacle and boundary tests: `adaptive3d_boundary_clear_parity`, `a_lift_rises_to_the_plane_only_over_a_clamp_k3`, `a_manual_retract_rises_over_the_clamp_k1`, `an_obstacle_stays_on_the_table_in_a_flipped_setup_k1`, `a_snippet_join_rises_to_the_plane_b18`, `boundary_clip_invalidates_spans`, `a_failed_collision_check_is_not_a_clean_one_core_g_colfail`, `alignment_pin_walls_and_2d_placer_p6`, `a_run_book_lists_every_setup_and_tool_change_runbook`, `setters_have_rows_wp15a`, `every_op_states_its_capabilities_w2_4`, `gate_tests_read_no_operator_paths_f155`, `every_ignore_states_its_kind_f152` | ok |
| `every_op_conforms_w4` | 11 passed; 1 failed: check 6, the known red |
| `every_op_keeps_its_toolpath_g_opgolden` | FAILED, 36 changes; not mine (below) |
| `lateral_setup_end_to_end` | 1 passed; 3 failed; not mine (below) |
| `cargo test -p rs_cam_core -q --lib` | 2998 passed; 8 failed; 15 ignored; not mine (below) |
| `-p rs_cam_viz --lib` | ok. 739 passed; 0 failed; 2 ignored |
| `-p rs_cam_mcp` | ok. 42 passed |
| `-p rs_cam_cli -q` | ok. 130 passed, 23 binaries |
| clippy, full line | clean (`Finished`, exit 0) after two lint fixes (below) |
| `rustfmt --edition 2024 --check` on the 6 files | ok |

Two lint fixes after the first clippy runs:

- The evidence test lost an `#[expect]` for the cast lints. These lints
  do not fire in the test crate, so the expectation was unfulfilled.
- The `tests` module of `boundary.rs` now expects `clippy::expect_used`
  (the previous agent's tests call `expect`; core `CLAUDE.md` permits it
  in a test module).

Neither fix changes behaviour. The test runs above came before them; the
clippy run compiled every target after them.

## Reds that are not mine

Method: the five source files of this change set back to `HEAD`, the
same command, then my files restored (`cmp` checks each). The other dirty
files of the tree (`compute/catalog.rs`, `catalog/tests.rs`, the viz
files) stayed as they are, so "on HEAD" means "HEAD plus the other
session's work".

1. `every_op_keeps_its_toolpath_g_opgolden`: the same 36 changes, line for
   line, without my change. Rows: `pencil/rest` (3), `unified_finish/claims`
   (9), `unified_finish/fresh` (9), `unified_finish/no_c2_no_hookup` (9),
   `unified_finish/rest` (6). 10 rows are in
   `planning/feeds_contract_2026-11-03/opgolden_known_46_rows.txt`; 26 are
   not. No fixture of the moved arms has an obstacle.
   Command: `cargo test -p rs_cam_core -q --test every_op_keeps_its_toolpath_g_opgolden`.
2. `lateral_setup_end_to_end`: the same 3 tests fail without my change:
   `a_front_setup_pocket_cuts_a_two_dimensional_region_in_its_work_plane`,
   `a_front_setup_drill_descends_along_local_z_at_the_drawing_coordinates`,
   `a_lateral_setup_keeps_the_tool_out_of_its_obstacle`. Each refuses with
   `NotSet { op: "Pocket", kind: Feeds, fields: ["plunge_rate", "spindle_rpm"] }`
   before any geometry.
   Command: `cargo test -p rs_cam_core -q --test lateral_setup_end_to_end`.
3. `--lib`: the same 8 tests fail without my change (`-- --exact`, 0
   passed; 8 failed): `adaptive3d::tests::a_fresh_level_cuts_the_band_of_a_sweep_region_p43`,
   `a_slot_narrower_than_the_field_is_cut_to_its_floor_p44`,
   `planner_sim_dexel_parity_contour_parallel`,
   `planner_sim_dexel_parity_contour_parallel_world_stock_declared`,
   `planner_sim_dexel_parity_geodesic_adaptive`,
   `planner_sim_dexel_parity_geodesic_adaptive_world_stock_declared`,
   `compute::simulate::tests::column_deviations_pointwise_against_flat_model`,
   `feeds::envelope::tests::the_envelope_meets_its_time_budget` (a time
   budget, 1080 ms over, on a loaded machine).
   Command: `cargo test -p rs_cam_core -q --lib -- --exact <the 8 names>`.

## Open points

- `lateral_setup_end_to_end::a_lateral_setup_keeps_the_tool_out_of_its_obstacle`
  refuses on feeds before the boundary, so it does not test this change.
- The collapse names an obstacle when its footprint (with clearance, no
  tool term) meets the area with no keep-out. Under `Inside`, a keep-out
  that only its tool term brings into the area is not named; the old text
  then shows.
- The planner outline keeps the whole outline when the footprints split
  it. Adaptive3d then plans some motion in the keep-out, and the centre
  and the clip remove it. At HEAD the outline had the raw keep-out as a
  hole, which gave an invalid polygon when it crossed the edge.
- The 26 unknown golden rows and the 8 `--lib` reds need an owner; they
  are present without this change.
