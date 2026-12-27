# `maps/` — grid-walk maps and their bounded caches

One grid walk over the model bounding box, labelled per cell. The entry points
are `maps::tier_map::compute_tier_map` and `maps::reach_map::compute_reach_map`.

## Files

- `mod.rs`, `grid.rs` — the facade, the grid and the row walk.
- `tier_map.rs`, `tier_islands.rs` — the multi-tool tier label per cell, and
  the per-tier island sets. `tier_flute_reach.rs` — the F3c advisory: owned
  cells the tool reaches only with the body above its flutes.
- `reach_map.rs` — the per-tool reach map. `rest_heatmap_mesh.rs` — a map to
  a mesh. `tool_shape_key.rs` — the bit-exact cutter shape identity.
- `memo.rs`, `geom_cache.rs`, `tier_map_cache.rs`, `reach_map_cache.rs`,
  `finish_surface_cache.rs` — the bounded, mesh-identity memos. P4.7: `cached_flat_regions` builds an STL's faces; `peek_flat_regions` never builds (frame loop). SEL-2: the pick table (own `MeshMemo`, no count cap, the dead-mesh sweep bounds it): `cached_bvh` builds, `peek_bvh` never builds and sweeps on a miss.

## Invariants

- The reach map is a top-down UPPER estimate, measured up to the part outline
  (R7d). Red at or below the floor is unresolved arithmetic, not geometry.
- `stock_to_leave` is an intentional offset. It is never a reach tolerance.
- A cache key holds the mesh identity and the tool shape key (GUI: `ReachRequestKey`).
- `reach_map_for_mesh`, `stats`, `reset_stats`, `cache_len`, `clear`, `bvh_stats`,
  `bvh_cache_len` and `clear_bvh` are `test-support` doors, not product API.
- `geom_cache::cached_transform` keeps two copies of one mesh: the stock-relative one (the deviation model) and the one of the
  last turned setup. With one slot the two evict each other (`--lib a_turned_setup_keeps_the_stock_relative_copy_g_devframe`).
- A map states its grid once, as `map.grid` (`ReachMap.grid` is flattened).
- The flute-reach pass reads `MountedBody::first_above_flutes` and calls `stock::collision::body_segment_penetration_mm`.
  It reports; it never moves a cell out of a tier.

## Sentries

- With `--features test-support`: `reach_map_p5`, `reach_map_residual_p5_1`,
  `tier_map_walk_t1`, `tier_map_slope_t2`, `tier_map_cache_t3`, `stl_flat_regions_are_face_items_p4_7`, `a_reimport_drops_the_pick_index_sel2`; with `step` too: `a_flat_top_reads_reached_to_its_edge_r7d`.
- Without it: `tier_islands_i1`, `tier_islands_speck_weld`,
  `tier_map_flute_reach`, `the_test_doors_are_gated_fld0405`, `an_off_grid_query_reads_no_band_perf5` (W1), `a_small_hole_in_a_fine_island_is_filled_g_holefill` (G-HOLEFILL: `TierIslandParams::fill_holes_below_mm2`, off at 0), `a_formed_residual_has_no_slope_bias_g_formed` (G-FORMED: `ResidualTreatment::Formed`).

## Do not

- Do not read a tier seam as a defect. The band swallows the coarse tool's
  slivers by design (G-OVERLAPFILL); its width is plan F2, still open.
- Do not raise the raise bound (default 0, ceiling 3): it welds specks (F1).
