# `adaptive3d/` — 3D adaptive clearing (entry `adaptive_3d_toolpath_output_with_cancel`)

## Files
- `mod.rs`, `ClearingStrategy3d`; `clearing.rs` Z-level engine, the slice `clear_z_level_slice` (per region: `clear_one_region`); `path.rs` Z levels, level loop, emitter; `search.rs` clear-path test.
- `centre_clip.rs` boundary clip; `outer_band.rs` boundary reach, region clip; `region_map.rs` By Area map; `rest_regions.rs` rest op regions; `rest_region_filter.rs` the ONE rest region filter (remaining stock only).
- `level_contour.rs` "Contour each level" (C4), wall pass `region_wall_pass`, region contour, `strip_pass` (`StripTops`; `FloorSteps`: a step inside a band), `unleave_cut_pieces`; `standing.rs` the ONE read of standing stock; `one_pass.rs` the ONE one-pass rule. `complete_level.rs` cuts, on fresh stock, wood over the limit of the next level.
- `keep_down.rs` the ONE 3D keep-down read and the router; `intended_floor.rs` the ONE level floor (`level_floor_z`; never inline it); `entry_ramp.rs` the ONE ramp shape (`EntryRamp`); `left_stock.rs` the record of each left region (`LeftWhy`; a new drop site records there).

## Invariants
- A region and a left piece are in tool-centre space. Never inset a region to judge it; the one drop rule is F-038 against `min_region_cut_length_mm`; on remaining stock its wood counts too (`contour_cut_worth_mm`).
- Set `OnePassHold::RemainingStock` only on remaining stock, never from `initial_stock`. The fresh wall line reads the RAW outline, never the grown one.
- `complete_level`: find with `stock_top_z_at`, cut with `StripTops`.
- `StripTops`: never count a centre on the disc edge as cut. Never add a depth rule at a segment door.
- `trochoid_cap_mult` and `engagement_measure` are load-only. Entries read `ResolvedEntry`; `clamp_descents_to_limit` raises a `No` tool's points only up; a centre-cutting tool keeps its path.
- `run_start`: a core tool links to a run; an entry leaves a wedge. `entry_bore_rule`: the ONE helix bore rule.
- `max_stay_down_distance_mm` is the ONE stay-down dial. A link down 0.5 mm or less can meet wood (`link_footprint_ok`). Never give `emit_ramp` a direction outside `plan`. Every entry chord passes `EntryFrame::chord_lift`.
- A route replaces the travel, never the entry's cut.
- The planner stamps the path that ships (G-SIMCORE): segment merge before the stamp; an entry stamps only with its cut; cuts stamp from `PlannerCursor::tool_pos`; never delete a stamped segment; every segment passes `centre_clip` before its push. `chord_tolerance` is the ONE RDP rule. `path::emitted_cut_path` and `emitted_link_path` are the ONE pipelines of emitter and stamp.
- `depth.rest_top_z` caps only the plan START. ONE Depth/Pass Z plan (`step_levels`).
- `step_verdict`: the ONE rule for a lifted step. The stamp reads each shipped move, `emit_fed_moves` slows it: a descent into wood (G-DROPFEED), a sweep over the ceiling (`shipped_loads`; `step_load` under-reads a slot).
- OPEN: no lib parity test has `one_pass_hold` on.

## Sentries
`cargo test -p rs_cam_core -q --features test-support --test <name>`: `adaptive3d_plan_matches_merged_path_g_plansimgap`, `adaptive3d_planner_never_ahead_of_emitted_path`, `adaptive3d_emission_byte_parity`, `adaptive3d_boundary_clip_leaves_no_phantom_stock_g_boundaryphantom`, `a_rough_plans_its_cut_and_link_descents_to_the_core_limit_k5_centrecut`, `a_ramp_entry_keeps_to_its_planned_footprint_p39`, `a_rest_consumer_stays_inside_the_source_boundary_d48`, `a_core_tool_cuts_its_wall_line_at_the_level_g_ringwedge`, `a_contour_parallel_rough_of_a_core_tool_leaves_no_wedge_g_cpwedge`, `a_descent_into_wood_holds_the_plunge_rate_g_dropfeed`, `a_perimeter_sweep_holds_the_pass_load_row27`. Lib: `--lib _p39` .. `_p46`, `_5l`, `_c4`, `_d55`, `row27`, `row34`, `row35`, `rest_filter`, `adaptive3d::keep_down`. Private tests: `tests::ContextFixture`. `geodesic_adaptive_holds_the_pass_load_c12`: `--ignored`.

History: `planning/folder_notes/rs_cam_core__adaptive3d.md`.
