# `geometry/` — derived geometry

Regions, grids, distance fields, contours and the machining boundary. The
principal type is `RegionSet`; the boundary entry points are
`effective_boundary` and `clip_annotated_to_boundary_set` (P29-8e: it takes and gives a `Reentering`; the clip walk records its re-entry descents in `ClipReentries`, and `stay_plunges` names why they stay plunges; review F9: `Reentering::none`, `stay_plunges` and `PlungesStay` are crate-private, `PlungesStay::NoOperation` exists only in a test build, and a test outside the crate takes `none_for_tests` and `plunges_with_no_operation_for_tests`; P31 A: a re-entry into a kept piece of a lift in place goes down only to the top of the kept piece, `--lib a_reentry_into_a_lift_in_place_stops_at_its_top_p31`).

## Files

- `mod.rs` — the facade.
- `boundary.rs` — the machining boundary and `ToolContainment`.
- `region_set.rs`, `region_mask.rs` — the region set and the mask to polygon
  extraction (F199: the one `region_polygons_from_mask_reported`; name its `cap`; the crate-private `region_polygons_from_mask_uncapped` serves `adaptive3d::rest_regions`, memory 2026-11-23).
- `grid2.rs`, `grid_field.rs` — the generic row-major grid and its math.
- `marching_squares.rs`, `contour_extract.rs` — contour extraction.
- `monotone_cells.rs` — the boustrophedon decomposition of a finish region.
- `edge_distance.rs`, `fiber.rs` — the indexed point-to-boundary distance
  field, and the fiber and interval types for push cutter and waterline.
- `edge_grid.rs` — THE uniform edge grid (one stamp rule, one-cell halo);
  `EdgeDistanceField` and the clip `ClipEdges` (`boundary.rs`) read it.
- `enriched_mesh.rs` — a triangle mesh with BREP face-group metadata.
- `nn_order.rs`, `point_runs.rs`, `arc_util.rs` — shared primitives.

## Invariants

- A setup-local boundary and a world-frame boundary are different. Keep the frame with the boundary; never mix the two in one comparison.
- An empty containment set passes `clip_annotated_to_boundary_set`
  unclipped. The session refuses that case (G-BOUNDCOLLAPSE,
  `ProjectSession::boundary_collapse`); a new caller must refuse it too.
- `build_enriched_mesh` refuses with `EnrichedMeshError`, never a `String`.
- G-LIVELINK: `clip_annotated_to_boundary_set_keeping_links` keeps a straight fed move whole when its exact ends are in `Produced::airborne_links`, the walk stands at its start, and it lies inside the link room (the keep-outs and the offsets of the boundary, `ProjectSession::airborne_link_room`). Only the boundary permit does this; the K1 obstacle step clips every move. `--lib g_livelink`.

## Sentries

- `cargo test -p rs_cam_core -q --test boundary_clip_escape_f1 --test silhouette_boundary_has_no_holes_r1`
- `cargo test -p rs_cam_core -q --test monotone_cell_decomposition_c2`
- `cargo test -p rs_cam_core -q --test skipped_boundary_offset_f8`
- `cargo test -p rs_cam_core -q --test nn_order_scaling_g5_g6`
- `cargo test -p rs_cam_core -q --test thin_organic_island_widths`
- `cargo test -p rs_cam_core -q --lib g_raycastslab` (the slab index of `polygon.rs` gives the ray cast answer; `RegionSet::contains` reads it)

## Do not

- Do not copy a grid walk. Use `grid2.rs` or `maps/grid.rs`.
