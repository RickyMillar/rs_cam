# Folder notes: `crates/rs_cam_core/src/finish`

This file holds the text of `crates/rs_cam_core/src/finish/CLAUDE.md` at d5ace9489, before the
4,000-character trim of 2026-12-10. The folder file keeps the live map,
invariants, traps and sentries in short form. This file keeps the dated
history, the reasons, the layout detail and the phase tags. Each section
below is the original section, unchanged.

## `finish/` — 3D finishing strategies

Every 3D finishing strategy and the unified planner. The entry point is
`finish::unified_finish`, or a named strategy module for a solo operation.

### Files

- `mod.rs`, `finish_setup.rs` (facade, surface sampling); `finish_planner.rs`, `unified_finish.rs`,
  `unified_finish/` (planner; the composed op; `band_kernels.rs`, `region_routing.rs`).
- `composed.rs` — the W6.4 composed shape: `compose` (classify, cut each region, route).
  `rest_detector.rs` — the rest DETECTOR stage (W6.4.1) and the probe ball.
- `scallop*.rs`, `scallop/` — rings, height formulas, iso-field. `pencil*.rs`, `pencil/` —
  detectors, chaining, emission. `crest_lines.rs`, `crease_paths.rs`, `classify_probe.rs`.
- `steep_shallow.rs`, `horizontal_finish.rs`, `ramp_finish.rs` (P22-0c-3: a core tool laps at `max_ring_slope`; P22-0c-4: a ring inside the core is a `HelixCore` `NoPass` row), `radial_finish.rs`, `spiral_finish*.rs`
  — single-strategy finishes. `surface_link.rs` — `relink_fragments`, `shape_under_ceiling`. `depth_steps.rs` — G-MAXDEPTH extra cuts over thick stock (`plan_depth_steps`, the `before` form; pure, B2 wires it; the rule holds at the samples, between them `d + G`, `between_sample_gap_mm`; order `cut_order`: the nearest area, level descending, then place by `order_by_place` (a run may go reversed, `ExtraRun::reverse`); both on `nn_order::NearestPicker`): `--test a_finish_through_thick_stock_takes_depth_steps_g_maxdepth`, `--lib finish::depth_steps`.
- Research (`--features research,test-support`, `-- --ignored`): `conformal_spiral*.rs`, `direction_field.rs`, `spiral_finish_compact.rs`.

### Invariants

- A finishing-strategy verdict recorded before 2026-08-04 is superseded. See
  `planning/review_2026-07-29/SUPERSEDED_CONCLUSIONS.md`.
- The pencil NMS detector stands; no flow-accum spine (`../surface/CLAUDE.md`).
- The iso-scallop `iso_field` dial is live; it beats raster at a matched finish.
- Never gate on an aggregate without rendering the surface.
- Every straight feed tracks the drop-cutter surface (G-TIERBURIAL,
  `surface/chord_refine.rs`): ring chords and connectors, the raster and
  waterline bands (`refine_band_chords`), a link with a tolerance.
- W6.4: a composed op (Unified Finish, Steep and Shallow) states its barriers only through
  `order_constraints`; its rest rule (`composed::ComposedRest`) and link stage come from the runner. A product rest field comes only from `rest_detector::detect_rest`; a caller keeps its
  own tier list. Every finishing link under a ceiling takes `surface_link::shape_under_ceiling` (B16), except pencil: its lift is `pencil/emission.rs` `plan_link_lift` (G-LINKLOAD) and its link is not chord-refined (G-TIERBURIAL open);
  its last leg is `push_link_landing`: into standing stock it is an `EntryPlunge` at the plunge feed (B20). G-LIVELINK: a lifted link clears its ceiling by `MACHINED_GROUND_CLEARANCE_MM` (0.5 mm, operator ruling 2026-11-27; at least one stock cell) where every column under the tool is machined (`DexelGrid::machined`), else by `PLUNGE_CLEARANCE_MM`; the traverse is the taut string (`taut_string`: the upper convex hull of the required heights, only its vertices emitted); the flush test does not change. Part B: a `flush_ride` op over a stock snapshot takes `shape_sloped_lift`: the clearance fades in over one envelope radius from each end, an end at or above `r = max(surface, required_tip_z)` is a hull point (no vertical leg), an end under `r` keeps its leg; each chord holds `r + c` (a failing end chord puts its end back on its leg). Part C: `landing_at` plunges only when `required_tip_z(entry) - entry.z > FLUSH_EPS_MM`. Part A: the kernel records each XY move of a lifted link that may leave the territory in `Produced::airborne_links`; the boundary clip keeps it whole. `--test a_lifted_link_slopes_from_its_ends_g_livelink`, `--test a_lifted_link_survives_the_boundary_clip_g_livelink`. The after-plan link (Drop Cutter, Waterline) and the G-MAXDEPTH extra-cut link with no obstacle (`session/compute/max_depth.rs`) read the op's live stock of the link's own chain (`LinkStockRead::LiveChain`) only under `LaterStages::KeepChains`; every other caller reads the snapshot. `--test a_link_reads_the_live_stock_g_livelink`.

### Sentries

- `cargo test -p rs_cam_core -q --test finish_resolution_policy_pr3 --test classification_strategy_m3
  --test a_scallop_ring_connector_rides_the_surface_g_tierburial --test fed_chords_ride_the_surface_g_tierburial`
- `... --test scallop_iso_field_config --test the_research_arms_are_feature_gated_fin01`; G-RINGLIMIT (a cascade at its ring limit with interior left refuses, `OperationError::RingLimit`): `--test a_truncated_scallop_cascade_refuses_g_ringlimit`; F030: `--lib finish::horizontal_finish` (`HorizontalFinishParams::refuse`)
- `wanaka_decomposes_to_order_ten_regions` (`#[ignore]`; long) in `--test finish_planner_wanaka_decompose`; its tables: `..._wanaka_diagnostics`.
- W6.4: `--test a_link_between_regions_clears_standing_stock_b16`, `--lib finish::unified_finish`; B20: `--test a_lifted_link_lands_as_an_entry_b20`; D1 (iso-field links read the one ceiling): `--test a_scallop_iso_field_link_clears_standing_stock_d1`;
  W6.4.6 (Steep and Shallow rest + `hookup_mm` links): `--lib finish::steep_shallow`, `--test steep_shallow_cuts_only_the_rest_w6_4_6`.
