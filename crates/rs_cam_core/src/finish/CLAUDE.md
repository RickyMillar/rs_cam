# `finish/` — 3D finishing strategies

Every 3D finishing strategy and the unified planner. Entry:
`finish::unified_finish`, or a solo strategy module.

## Files

- `mod.rs`, `finish_setup.rs` (facade, surface sampling); `finish_planner.rs`, `unified_finish.rs`, `unified_finish/` (`band_kernels.rs`, `region_routing.rs`).
- `composed.rs`: `compose` (classify, cut, route). `rest_detector.rs`: the rest DETECTOR and the probe ball.
- `scallop*.rs`, `scallop/`: rings, height formulas, iso-field. `pencil*.rs`, `pencil/`: detectors, chaining, emission. `crest_lines.rs`, `crease_paths.rs`, `classify_probe.rs`.
- `steep_shallow.rs`, `horizontal_finish.rs`, `ramp_finish.rs` (a core tool laps at `max_ring_slope`; a ring inside the core is a `HelixCore` `NoPass` row), `radial_finish.rs`, `spiral_finish*.rs`: solo finishes. `surface_link.rs`: `relink_fragments`, `shape_under_ceiling`. `depth_steps.rs`: G-MAXDEPTH extra cuts over thick stock (`plan_depth_steps`, pure; `cut_order`, `order_by_place` on `nn_order::NearestPicker`).
- Research (`--features research,test-support`, `-- --ignored`): `conformal_spiral*.rs`, `conformal_spiral/`, `direction_field.rs`, `spiral_finish_compact.rs`.

## Invariants

- A finishing verdict recorded before 2026-08-04 is superseded (`planning/review_2026-07-29/SUPERSEDED_CONCLUSIONS.md`).
- The pencil NMS detector stands; no flow-accum spine (`../surface/CLAUDE.md`). The iso-scallop `iso_field` dial is live.
- Never gate on an aggregate without a surface render.
- Every straight feed tracks the drop-cutter surface (G-TIERBURIAL, `surface/chord_refine.rs`): ring chords (seed ring: `FlattenPolicy::apply_sample_bound`; no region test), connectors, raster and waterline bands (`refine_band_chords`), a link with a tolerance.
- A composed op states its barriers only through `order_constraints`; its rest rule (`composed::ComposedRest`) and link stage come from the runner. A product rest field comes only from `rest_detector::detect_rest`.
- Every finishing link under a ceiling takes `surface_link::shape_under_ceiling`, except pencil: its lift is `pencil/emission.rs` `plan_link_lift`, not chord-refined; its last leg `push_link_landing` into standing stock is an `EntryPlunge` at the plunge feed.
- G-LIVELINK: a lifted link clears by `MACHINED_GROUND_CLEARANCE_MM` where every column under the tool is machined (`DexelGrid::machined`), else by `PLUNGE_CLEARANCE_MM`; the traverse is `taut_string`. A `flush_ride` op over a snapshot takes `shape_sloped_lift`; `landing_at` plunges only above `FLUSH_EPS_MM`. `Produced::airborne_links` keeps a lifted link whole through the boundary clip. Only under `LaterStages::KeepChains` does a link read the live chain stock (`LinkStockRead::LiveChain`); every other caller reads the snapshot.

## Sentries (`cargo test -p rs_cam_core -q --test`)

- finish_resolution_policy_pr3, classification_strategy_m3, a_scallop_ring_connector_rides_the_surface_g_tierburial, fed_chords_ride_the_surface_g_tierburial, a_finish_ring_on_a_straight_edge_follows_the_surface_g_seedring, a_seed_ring_cuts_every_edge_of_its_region_g_seededge, scallop_iso_field_config, the_research_arms_are_feature_gated_fin01, a_truncated_scallop_cascade_refuses_g_ringlimit (`OperationError::RingLimit`), a_finish_through_thick_stock_takes_depth_steps_g_maxdepth.
- a_link_between_regions_clears_standing_stock_b16, a_lifted_link_lands_as_an_entry_b20, a_scallop_iso_field_link_clears_standing_stock_d1, steep_shallow_cuts_only_the_rest_w6_4_6, a_lifted_link_slopes_from_its_ends_g_livelink, a_lifted_link_survives_the_boundary_clip_g_livelink, a_link_reads_the_live_stock_g_livelink.
- `--lib`: `finish::depth_steps`, `finish::horizontal_finish` (`HorizontalFinishParams::refuse`), `finish::unified_finish`, `finish::steep_shallow`.
- `wanaka_decomposes_to_order_ten_regions` (`#[ignore]`, long) in `--test finish_planner_wanaka_decompose`; tables: `..._wanaka_diagnostics`.

History and reasons: `planning/folder_notes/rs_cam_core__finish.md`.
