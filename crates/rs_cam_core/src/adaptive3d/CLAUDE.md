# `adaptive3d/` — 3D adaptive clearing (entry `adaptive_3d_toolpath_output_with_cancel`)

## Files
- `mod.rs` facade, `ClearingStrategy3d` (`ContourParallel`, `GeodesicAdaptive`); `clearing.rs` Z-level engine, `AreaMask`, the slice `clear_z_level_slice` (per region: `clear_one_region`); `path.rs` Z levels, level loop, emitter; `search.rs` clear-path test.
- `centre_clip.rs` session boundary clip; `outer_band.rs` boundary reach and region clip (G-CLIPAIR); `region_map.rs` By Area map; `rest_regions.rs` regions left to a rest op; `rest_region_filter.rs` the ONE rest region filter (set on remaining stock only).
- `level_contour.rs` "Contour each level" (C4), wall pass `region_wall_pass`, region contour, `strip_pass` (`StripTops`; `FloorSteps`: a step inside a band), `unleave_cut_pieces`; `standing.rs` the ONE read of standing stock; `one_pass.rs` the ONE one-pass rule (`OnePass`, dial `linking.one_pass_hold`). `complete_level.rs` cuts, on fresh stock, wood over the limit of the next level.
- `keep_down.rs` the ONE 3D keep-down read and the router; `intended_floor.rs` the ONE level floor (`level_floor_z`; never inline it); `entry_ramp.rs` the ONE ramp entry shape (`EntryRamp`); `left_stock.rs` the record of each region the plan leaves (`LeftWhy`, `LeftStock`; a new drop site records there).

## Invariants
- A region and a left piece are in tool-centre space. Never inset a region by the tool radius to judge it; the one drop rule is the F-038 forecast against `min_region_cut_length_mm`.
- `RemainingStock` for `one_pass_hold` is set only on remaining stock; never derive it from `initial_stock`. The fresh-stock wall line reads the RAW outline, never the grown outline.
- `complete_level`: find with `stock_top_z_at`, cut with `StripTops`.
- `StripTops`: never count a centre on the disc edge as cut. Never add a depth rule at a segment door.
- `trochoid_cap_mult` and `engagement_measure` are load-only. Entries read `feeds::entry_rule::ResolvedEntry`; `clamp_descents_to_limit` raises a `No` tool's points only up; a centre-cutting tool keeps its path bit for bit.
- `run_start`: a core tool links to a run; an entry leaves a wedge. `entry_bore_rule`: the ONE helix bore rule.
- `max_stay_down_distance_mm` is the ONE stay-down dial. No link feeds down into stock. Never give `emit_ramp` a direction outside `plan`. Every entry chord passes `EntryFrame::chord_lift`.
- `Adaptive3dParams` groups: `geometry`, `depth`, `linking`; a new dial joins its group. A route replaces the travel, never the entry's cut.
- The planner stamps the path that ships (G-SIMCORE): segment merge before the stamp; an entry stamps only when a cut commits it; cuts stamp from `PlannerCursor::tool_pos`; never delete a stamped segment; every segment passes `centre_clip` before its push. `Adaptive3dGeometry::chord_tolerance` is the ONE RDP rule. `path::emitted_cut_path` and `emitted_link_path` are the ONE pipelines of emitter and stamp.
- `depth.rest_top_z` caps only the START of the plan. ONE Depth/Pass Z plan (`path.rs::step_levels`); no step ladder.
- OPEN: no lib parity test runs with `one_pass_hold` on.

## Sentries
`cargo test -p rs_cam_core -q --features test-support --test <name>`: `adaptive3d_plan_matches_merged_path_g_plansimgap`, `adaptive3d_planner_never_ahead_of_emitted_path`, `adaptive3d_emission_byte_parity`, `adaptive3d_boundary_clip_leaves_no_phantom_stock_g_boundaryphantom`, `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`, `a_ramp_entry_keeps_to_its_planned_footprint_p39`, `a_rest_consumer_stays_inside_the_source_boundary_d48`, `a_core_tool_cuts_its_wall_line_at_the_level_g_ringwedge`, `a_contour_parallel_rough_of_a_core_tool_leaves_no_wedge_g_cpwedge`. Lib: `--lib _p39` .. `_p46`, `_5l`, `_c4`, `_d55`, `row35`, `rest_filter`, `adaptive3d::keep_down`. A private-function test uses `tests::ContextFixture`. `geodesic_adaptive_holds_the_pass_load_c12` is `--ignored` (9 min).

History: `planning/folder_notes/rs_cam_core__adaptive3d.md`.
