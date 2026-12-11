# `surface/` — what the model surface looks like at a point

The two cutter walks and the derived surface fields. The entry point is
`surface::dropcutter::batch_drop_cutter`.

## Files

- `mod.rs` — the facade.
- `dropcutter.rs` — the drop-cutter walk for 3D finishing. `drop_over_candidates` is THE drop loop (`point_drop_cutter`, the tier map): HEAD candidate order, the seed drop (`seed_threshold`) only as a skip threshold (G-DROPFLOOR). `point_drop_cutter` also skips the index cells that `tool::CellCut` proves idle (`SpatialIndex::with_query_cut`; never the axis cell; G-DROPCUTTER3). `chord_refine.rs`
  — split a straight feed that leaves the drop-cutter surface (G-TIERBURIAL). `chord_lift.rs` — raise each chord of a fed path to the model plus the leave (G-DRAPEGAP; P40: the 3D Rough cuts and links, and every ramp and helix entry).
- `pushcutter.rs` — the horizontal push along a fiber at constant Z.
- `slope.rs` — surface slope analysis and the heightmap infrastructure.
- `rest_field.rs` — the rest-depth-field pencil detector (tool-offset space).
  `stock_reference.rs` — the ONE stock-vs-mesh XY overlap guard (W2.1).
- `reach.rs` — the canonical valley-reach policy: how wide a band around a
  rest centreline a tool can reach.
- `flow_accum.rs` — D8 flow routing on a rasterised heightfield.
- `merge_tree.rs` — the pocket join tree of a tool-CL grid (h-minima,
  minimum area). Research only; no product path reads it.

## Invariants

- A drop-cutter query off the mesh must abstain, not return zero.
- `flow_accum` traces surface drainage. That is a different curve family from
  a rest ridge. Keep the module; do not route pencil through it.
- The valley-reach policy is canonical. Do not derive a second band width.
- A rest reference takes the stock only through `StockReference::resolve`.
  The tool tier after an `Absent` is the caller's own dial.
- `RestGrid` states its grid once, as `grid.grid` — a `maps::grid::GridSpec`.
  `SurfaceHeightmap` and `SlopeMap` keep their own `rows`/`cols`/`cell_size`
  layout on purpose (anisotropic steps, rotated frame).
- `GridZ::is_covered` is a test door behind the `test-support` feature. A
  product path reads a cell through `z_at`, and matches the variant.

## Sentries

- `cargo test -p rs_cam_core -q --test reach_policy_pr4`; `... -q --lib stock_reference`
- `... --features test-support -q --test grid_z_uncovered_contract_c2`
- `cargo test -p rs_cam_core -q --features test-support --test rest_routing_probe_e9 --test catchment_basin_census_w0`
- `... --test drop_cutter_off_mesh --test waterline_sees_material_above_the_flute_top_g_flutetop --test an_off_grid_query_reads_no_band_perf5` (W1); `... --test the_drop_floor_changes_no_bit_g_dropfloor --test the_drop_slack_covers_each_skipped_triangle_g_dropslack` (a skip needs `Triangle::drop_slack_holds`)
