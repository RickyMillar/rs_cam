# VBIT_FLAT_TIP report: steps V1 to V6 and V8 (2026-12-11)

Design: `VBIT_FLAT_TIP_DESIGN.md`. Implementer report. The lead commits.
V7 (the `found` result of `facet_drop`) is not in this stage.

## 1. Result per step

| Step | Result |
|---|---|
| V1 owners, private tip, constructor argument | pass |
| V2 feeds hint and RPM path read the tip | pass |
| V3 stock table `Cone { tan_half_angle, tip_radius }`, `cone_tip_lift` | pass (no `DropModel` change; `skip_total` gets only `+ cone_tip_lift()`) |
| V4 drop cutter (`facet_drop` candidate A, `edge_drop` disc clamp) | pass |
| V5 push cutter (`facet_push_with`, `facet_radius_vectors`) | pass |
| V6 generators (V-carve, chamfer, inlay, edge clear, curve engrave, catalog, bevel depth) | pass |
| V8 docs, the new sentry, the scan, the viz ghost | pass |

## 2. Files and line ranges (post-edit line numbers)

Core, `crates/rs_cam_core/src/`:

- `tool/vbit.rs`: module doc 1-17; the owners `vbit_cone_radius_at_height`,
  `vbit_height_at_cone_radius`, `vbit_flank_height` 25-70; private
  `tip_radius` and `new(diameter, included_angle, tip_diameter, len)`
  71-125; `facet_drop` candidate A 225-260; `edge_drop` disc clamp
  260-330; `facet_radius_vectors` 405-415; the unit tests 420-780.
- `tool/mod.rs`: `RadiusVector` 286-310; the trait method
  `facet_radius_vectors` 576-590; the re-export 24-27.
- `stock/radial_profile.rs`: `Form::Cone { tan_half_angle, tip_radius }`
  51-125; `cone_tip_lift` 212-229; `height_at_dist_sq` 306-317; the
  `r_tip_sq` clamp in `lowest_surface_dist_sq` 387-407.
- `dexel_stock/stamping.rs`: `+ lut.cone_tip_lift()` 874-881, 923.
- `surface/pushcutter.rs`: `facet_push_with` 428-455.
- `feeds/mod.rs` 175-188, 653-657; `feeds/geometry.rs` 526-529;
  `feeds/section.rs` 258-264, 384-386.
- `ops/vcarve.rs` 4-10, 30-33, 65-77, 102-107, 206-217, 261-266;
  `ops/chamfer.rs` 92-160; `ops/inlay.rs` 45-54, 103-165, 321-353,
  403-476.
- `compute/edge_clear.rs` 20-24, 90-99; `compute/execute/curve_engrave.rs`
  67, 119, 164, 186-189, 279-292; `compute/operation_configs.rs` 564-595;
  `compute/catalog/cuts.rs` 203-212; `compute/cutter.rs` 36-43;
  `compute/feasibility.rs` 724-726; `session/compute.rs` 898-902.
- The mechanical `0.0` tip argument (66 sites): `tool/body.rs`,
  `surface/dropcutter.rs`, `feeds/cutter_constraints.rs`,
  `limits/resolution.rs`, `ops/project_curve.rs`, `tool_load/chipload.rs`,
  `tool_load/power.rs`, `dexel_stock/swept_surface_skip_tests.rs`,
  `feeds/tests.rs`, `benches/hot_paths.rs`, and the 21 test files under
  `tests/` that `git diff --stat -- crates/rs_cam_core/tests` lists.
- Folder docs: `tool/CLAUDE.md`, `stock/CLAUDE.md`, `dexel_stock/CLAUDE.md`.

Viz: `crates/rs_cam_viz/src/render/sim_render.rs` 502-504, 703, 755,
1010-1050 (`ToolGeometry::tip_radius`, `draw_vbit` reads
`vbit_flank_height` and draws the tip circle).

New tests:

- `crates/rs_cam_core/tests/a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip.rs`
- `crates/rs_cam_core/tests/one_vbit_shape_owner_g_vflattip.rs`

## 3. The one-owner map

| Reader | Door |
|---|---|
| `VBitEndmill::height_at_radius`, `width_at_height`, `center_height` | the three owners |
| `VBitEndmill::facet_drop`, `edge_drop`, `facet_radius_vectors` | `vbit_height_at_cone_radius`, `vbit_flank_height` |
| `RadialForm::Cone` / `Form::Cone` table, `cone_tip_lift` | `vbit_height_at_cone_radius` (`cone_tip_lift` calls it with tip 0 at `r_tip`) |
| `stamping.rs` skip bound | `lut.cone_tip_lift()` |
| feeds `engaged_diameter_at_doc` VBit arm, RPM path | `vbit_cone_radius_at_height` |
| `feeds/section.rs` area integral | allowed door (an integral, not a width) |
| V-carve `depth_at`, chamfer `chamfer_depth_mm`, inlay pocket `depth_at` | `vbit_height_at_cone_radius` |
| inlay plug surface | allowed door (signed `x = e - r_tip`; the owner clamps) |
| edge clear `clear_cl_z` | `vbit_height_at_cone_radius` with the tip of the cutter |
| `operation_configs::bevel_depth_mm` | piecewise, through the owner |
| GUI ghost `draw_vbit` | `vbit_flank_height` |

The scan `one_vbit_shape_owner_g_vflattip` holds the map for core. Its
allowed doors and their counts:

| File | Lines | Reason |
|---|---|---|
| `dexel_stock/mod.rs` | 1 | drill point cone |
| `feeds/section.rs` | 1 | area integral of the cone section |
| `finish/conformal_spiral.rs` | 2 | cotangent weight of a mesh angle |
| `ops/adaptive_shared.rs` | 3 | corner blend setback |
| `ops/drill_op.rs` | 1 | drill point depth |
| `ops/inlay.rs` | 2 | signed plug surface |
| `stock/radial_profile.rs` | 1 | `DropModel::Sqrt` coefficient `1 / t` |
| `tool/tapered_ball.rs` | 3 | tapered ball cone |

## 4. Moved pins and their derivations

Every moved pin has a tip above 0. No tip-0 pin moved.

1. `feed_explanation_snapshot_b3`: the test
   `the_two_doc_ratio_diameters_only_diverge_for_v_bit_geometry` is
   renamed `the_two_doc_ratio_diameters_agree_on_every_shape` (a break).
   Old: the hint gave `2 ap t` and the cutter gave `2 (r_tip + ap t)`, so
   the case "v-bit 20° Ø6, 1.0 mm tip flat" diverged. New: the hint reads
   the tip, so the list of divergent shapes is empty. The test asserts
   `effective_diameter_mm == 2 ap tan(10°) + 1.0` to 1e-9.
   The test sweeps the commanded DOC 0.1..12.0 mm and reads the clamped
   `ap` of each result. python3 at `ap = 1.0`: new `2*1.0*tan(10°) + 1.0 =
   1.352654`; old hint `0.352654`; the cutter `lookup_diameter_at(1.0)`
   gives `1.352654` in both. The divergence of the two DOC ratio scales
   is now 0 for the V-bit case.
2. `a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth`
   (`off_a_row_of_cells_the_depth_reads_low_by_at_most_the_resolution_bound`):
   the 20° V with the 0.3 mm tip now resolves its depth on a 0.2 mm cell.
   python3: `c = r_tip / (1/sqrt(2) - tan(10°)) = 0.15 / (0.707107 -
   0.176327) = 0.282603 mm > 0.2 mm`, so `depth_note` is `None`. The test
   asserts that value to 1e-9 and adds a sharp twin
   (`VBitEndmill::new(3.175, 20.0, 0.0, 12.0)`) that still gives the note
   "Engaged depth: not resolved".
3. `feeds/tests.rs` `engaged_diameter_at_doc_matches_lookup_diameter_at_across_shapes`:
   a new case "vbit 60deg, tip 1.0mm". The hint and the cutter agree:
   `2 (0.5 + doc tan 30°)`; at doc 1.0: `2.154701`.

## 5. Findings for an outline narrower than the tip (lead ruling 3)

- V-carve (`ops/vcarve.rs`): no finding type exists. `tracing::warn!`
  when no point cuts below the top. The toolpath still generates.
- Chamfer (`compute/execute/curve_engrave.rs`, before `run_layered`): no
  finding type exists. `tracing::warn!` when `chamfer_width + tip_offset
  <= r_tip`. The toolpath still generates (a pass at the top).
- Inlay: the floor inset starts at the tip flat (`floor_inset(..,
  tip_flat)`); no warning. Open point.
- Edge clear: no warning. Open point.

No op refuses.

## 6. Unknown tip (D12)

- Generator: an Unknown `v_tip_diameter` stops generation through
  `compute::not_set::tool_facts_not_set` (unchanged).
- Simulation: `build_cutter` reads `v_tip_planning_mm()`, which is
  `value_or(0.0)`; the simulation cuts a sharp cone.

## 7. Injections

New sentry `a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip`. Each injection
ran once, then `command cp -f` restored the file from a copy (cmp equal).

| Id | Final form | Result |
|---|---|---|
| J1 | `height_at_dist_sq` Cone arm passes `*tip_radius * 0.0` (the sharp `sqrt/t`) | red: S1, S2 ("30368 cells leave the truncated cone", top 0.0 want -0.158) |
| J2 | `lowest_surface_dist_sq`: `if false && q_star < r_tip_sq` (no clamp) | red: S2 |
| J3 | owner `h * tan_half_angle + tip_radius * 0.0` | red: S6 ("width at 0: 0.0 want 0.5") |
| J4 | `facet_drop`: `if false && r_tip > 0.0 && nxy_len > 1e-15` (candidate A off, contact at the axis) | red: S3 ("(b): tip z 2.0 want 2.25") |
| J5 | `edge_drop`: `if false && d_sq < r_tip_sq` (no disc clamp) | red: S3 |
| SJ | scan: `let _copy = dist / tan_half;` in `ops/vcarve.rs::depth_at` | red: "ops/vcarve.rs: 1 line(s), 0 allowed" |

## 8. Gates

Each line is quoted from the log (the `finished in` part is cut in the
list).

- New sentry and scan (after the last edit):
  `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.62s`
  (`a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip`),
  `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.51s`
  (`one_vbit_shape_owner_g_vflattip`).
- `--lib -- vbit radial_profile surface_skip the_six_cell_loops vcarve chamfer inlay feeds`:
  `test result: FAILED. 325 passed; 1 failed; 0 ignored; 0 measured; 2669 filtered out; finished in 74.13s`.
  The 1 failure is `feeds::envelope::tests::the_envelope_meets_its_time_budget` (expected red).
- Core `--lib` whole:
  `test result: FAILED. 2972 passed; 8 failed; 15 ignored; 0 measured; 0 filtered out; finished in 169.30s`.
  The 8 failures are exactly the names of `core_lib_red_at_head.txt`
  (p43, p44, the 4 `planner_sim_dexel_parity_*`,
  `column_deviations_pointwise_against_flat_model`,
  `the_envelope_meets_its_time_budget`). No tip-0 or tip>0 pin is red.
- Integration tests that build a V-bit, plus the brief's named nets (75
  binaries):
- `_litmatrix_scallop_refuses_flat`: ok. 6 passed; 0 failed; 0 ignored
- `a_buried_face_refuses_a_one_depth_op_ux1c`: ok. 5 passed; 0 failed; 0 ignored
- `a_flat_end_plunge_is_the_side_chip_over_z_g6`: ok. 6 passed; 0 failed; 0 ignored
- `a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip`: ok. 5 passed; 0 failed; 0 ignored
- `a_lead_curls_away_from_the_part_p6_0c`: ok. 13 passed; 0 failed; 3 ignored
- `a_measure_below_the_cell_says_so_on_its_row_g_resolution`: ok. 1 passed; 0 failed; 0 ignored
- `a_plunge_is_a_named_fraction_of_the_side_feed_g10`: ok. 10 passed; 0 failed; 0 ignored
- `a_pocket_cuts_past_open_sides_opensides`: ok. 0 passed; 0 failed; 0 ignored
- `a_printed_cell_serves_every_family_through_one_claim_g3`: ok. 8 passed; 0 failed; 0 ignored
- `a_printed_value_is_held_as_a_point_a2`: ok. 4 passed; 0 failed; 0 ignored
- `a_project_curve_keeps_within_the_flute_length_p35g`: ok. 4 passed; 0 failed; 0 ignored
- `a_refused_deflection_is_not_a_zero_g_t4`: ok. 5 passed; 0 failed; 0 ignored
- `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`: FAILED. 20 passed; 1 failed; 0 ignored
- `a_skin_on_finished_walls_reads_as_a_thin_layer_g_layer`: ok. 4 passed; 0 failed; 0 ignored
- `a_sloped_move_cuts_to_its_swept_envelope_sentry_g_sweptslope`: ok. 3 passed; 0 failed; 0 ignored
- `a_slot_reads_the_force_budget_under_every_op_p29_5`: ok. 4 passed; 0 failed; 0 ignored
- `a_step_chamfer_cuts_convex_edges_only_rc`: ok. 0 passed; 0 failed; 0 ignored
- `a_step_chamfer_stops_short_of_a_wall_chamferclear`: ok. 0 passed; 0 failed; 0 ignored
- `a_step_model_gives_edges_circles_and_points_ux7`: ok. 0 passed; 0 failed; 0 ignored
- `a_tool_outside_its_domain_is_refused_at_every_door_f029`: ok. 9 passed; 0 failed; 0 ignored
- `a_v_pass_ladder_starts_at_the_wood_under_the_v_p35h`: ok. 1 passed; 0 failed; 0 ignored
- `a_v_tip_flat_is_modelled_or_named_k5_vtipflat`: ok. 4 passed; 0 failed; 0 ignored
- `a_vbit_cut_meets_the_exact_cone_g_vbitcone`: ok. 3 passed; 0 failed; 0 ignored
- `a_vbit_groove_reports_the_wood_over_its_tip_g_vdepth`: ok. 4 passed; 0 failed; 0 ignored
- `a_vbit_row_is_read_at_its_printed_key_b4`: ok. 9 passed; 0 failed; 0 ignored
- `add_a_bore_takes_a_fitting_end_mill_q9`: ok. 2 passed; 0 failed; 0 ignored
- `adversarial_2d_campaign_r2`: ok. 6 passed; 0 failed; 1 ignored
- `alignment_pin_walls_and_2d_placer_p6`: ok. 7 passed; 0 failed; 0 ignored
- `an_unstated_centre_cutting_stops_generation_d12`: ok. 4 passed; 0 failed; 0 ignored
- `apply_reports_a_field_it_cannot_hold_g_notheld`: ok. 2 passed; 0 failed; 0 ignored
- `apply_writes_speeds_unless_a_pick_k2b`: ok. 2 passed; 0 failed; 0 ignored
- `band_stamping_determinism_s3`: ok. 5 passed; 0 failed; 0 ignored
- `capability_link_moves_safety`: ok. 17 passed; 0 failed; 0 ignored
- `chamfer_bevel_sits_on_the_edge_g_chamferside`: ok. 2 passed; 0 failed; 0 ignored
- `chamfer_inside_edge_bevels_into_the_material_g_chamferinside`: ok. 4 passed; 0 failed; 0 ignored
- `clueless_cells_refuse_and_backed_cells_ship_fm5`: ok. 5 passed; 0 failed; 0 ignored
- `edge_drop_matches_the_sampled_profile_g_tierburial`: ok. 4 passed; 0 failed; 0 ignored
- `engagement_denominator_m3`: ok. 6 passed; 0 failed; 0 ignored
- `every_declared_cut_is_judged_at_the_stated_point_p29_10`: ok. 4 passed; 0 failed; 0 ignored
- `every_engagement_floor_and_tool_default_names_its_row_p13a`: ok. 3 passed; 0 failed; 0 ignored
- `every_geometry_default_is_a_fraction_of_the_tool_d8`: ok. 1 passed; 0 failed; 0 ignored
- `every_limit_judges_every_declared_cut_p29_7`: ok. 12 passed; 0 failed; 0 ignored
- `every_op_conforms_w4`: FAILED. 11 passed; 1 failed; 0 ignored
- `every_op_declares_its_cuts_p29_3`: ok. 6 passed; 0 failed; 0 ignored
- `every_op_keeps_its_toolpath_g_opgolden`: FAILED. 0 passed; 1 failed; 1 ignored
- `feed_explanation_snapshot_b3`: ok. 8 passed; 0 failed; 0 ignored
- `folder_maps_name_real_files_f140`: ok. 4 passed; 0 failed; 0 ignored
- `inlay_pocket_and_plug_fit_g_inlaysplit`: ok. 5 passed; 0 failed; 0 ignored
- `lookup_parity`: ok. 3 passed; 0 failed; 0 ignored
- `lut_resolver_census_a6`: ok. 3 passed; 0 failed; 2 ignored
- `lut_resolver_purposes_a7`: ok. 2 passed; 0 failed; 0 ignored
- `one_body_for_every_reader_p22_0c`: ok. 4 passed; 0 failed; 0 ignored
- `one_engagement_before_and_after_the_simulation_k7`: ok. 2 passed; 0 failed; 0 ignored
- `one_record_on_every_surface_p29_10`: ok. 10 passed; 0 failed; 0 ignored
- `one_vbit_shape_owner_g_vflattip`: ok. 2 passed; 0 failed; 0 ignored
- `param_sweep`: ok. 0 passed; 0 failed; 52 ignored
- `pill_writes_clamped_value_g_pillclamp`: ok. 6 passed; 0 failed; 0 ignored
- `pin_holes_are_drilled_by_size_r1`: ok. 6 passed; 0 failed; 0 ignored
- `power_reads_the_true_engaged_section_p20d`: ok. 3 passed; 0 failed; 0 ignored
- `pushcutter_band_query_g1`: ok. 7 passed; 0 failed; 1 ignored
- `rapid_replay_shipped_gcode_s1`: ok. 7 passed; 0 failed; 1 ignored
- `rest_region_tip_radius_dilation_f1`: ok. 4 passed; 0 failed; 0 ignored
- `retract_intent_move_type_census_w6`: ok. 2 passed; 0 failed; 0 ignored
- `rubbing_floor_envelope_band_p1`: ok. 5 passed; 0 failed; 0 ignored
- `selection_refusals_name_the_item_p2_4`: ok. 28 passed; 0 failed; 0 ignored
- `sim_prefix_memo_s5`: ok. 21 passed; 0 failed; 0 ignored
- `suggest_refuses_what_the_registry_refuses_fm4`: ok. 3 passed; 0 failed; 0 ignored
- `swept_stamping_s1`: ok. 9 passed; 0 failed; 1 ignored
- `the_bending_section_is_one_sourced_fraction_g_bendeq`: ok. 5 passed; 0 failed; 0 ignored
- `the_onsrud_vbit_rows_serve_mdf_and_plywood_g2`: ok. 5 passed; 0 failed; 0 ignored
- `the_simulation_meets_the_swept_volume_g_simscan`: ok. 0 passed; 0 failed; 9 ignored
- `tool_geometry_hygiene`: ok. 6 passed; 0 failed; 0 ignored
- `tool_scale_semantics_pr2`: ok. 8 passed; 0 failed; 0 ignored
- `vcarve_cuts_nothing_outside_the_outline_g_vcarvelead`: ok. 2 passed; 0 failed; 0 ignored
- `vcarve_lift_bridge_b1`: ok. 1 passed; 0 failed; 0 ignored
  - opgolden: "36 changes", the same change lines as the baseline log
    `base_nets/every_op_keeps_its_toolpath_g_opgolden.log` (diff empty).
  - w4: the 1 known failure
    (`check6_every_schema_default_round_trips_and_every_driver_field_is_refused`).
  - restlevels: see open point 6.
- `cargo test -p rs_cam_viz -q --lib -j 2 -- --test-threads 2`:
  `test result: ok. 726 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 61.35s`
- `cargo test -p rs_cam_mcp -q`:
  `test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.33s`
  and `test result: ok. 0 passed; ...` (doc tests).
- `cargo test -p rs_cam_cli -q`: 24 binaries, all `ok` (the first:
  `test result: ok. 88 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.62s`).
- Full clippy (`--workspace --all-targets --features
  rs_cam_core/heavy-tests,rs_cam_core/research,rs_cam_core/test-support -D warnings`):
  exit 0. The only output is the future-incompat note for `nom v3.2.1`
  and `quick-xml v0.22.0` (dependencies).
- `folder_maps_name_real_files_f140`:
  `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out`.
- rustfmt `--check --edition 2024`: every changed and new `.rs` file
  passes.
- Folder docs: `tool/CLAUDE.md` 3956, `stock/CLAUDE.md` 3998,
  `dexel_stock/CLAUDE.md` 3983 bytes.
- Benchmark (profiling build of `gates.sh` lines 9-12, then
  `BASE=$HOME/.cache/rs_cam_simperf/band/wlwin bench.sh
  /home/ricky/.cache/rs_cam_simperf/vtip/run_01`): `IDENTICAL`;
  `cmp job.nc` equal; sha256
  `56e83bf2406a77c3c0179d78b1f8094a560b4e1832d8e23d4d13d2b0b03120b6` on
  both sides.

### A rule break during the gates

My script `run_int.sh` changes directory to the repository before it reads
its list file. I gave it a relative list path, so the list was empty and
the command became `cargo test -p rs_cam_core --no-fail-fast -- -q` with
no `--test`. It built and ran every core test target until the timeout
(exit 124). This breaks the rule "never `cargo test -p rs_cam_core`
without `--lib` or `--test`". The log is
`/tmp/claude-1001/s/707812270604/scratchpad/int2.log`. I took the results
of the 73 list binaries from it and ran the other 2 again by name.

The run also showed 29 red binaries outside the V-bit list:
`_litmatrix_rubbing_floor_clamp`, `a_body_zone_meets_the_stock_p22_0c`, `a_buried_project_curve_is_named_w6_5`, `a_clearing_cut_holds_the_pass_load_g_adaptpassload`, `a_geodesic_arc_end_reads_the_stock_p22f2`, `a_larger_rest_consumer_tool_refuses_d53`, `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift`, `a_rest_entry_does_not_peck_through_cleared_air_d55`, `a_sample_states_its_cut_kind_p29_3`, `adaptive3d_emission_byte_parity`, `adaptive_plans_every_inset_piece_g_adaptpieces`, `crease_own_region_pr6b`, `derived_stepover_pr6a`, `drill_material_plumbing_f016`, `every_wide_step_has_a_named_source_p22a`, `geodesic_adaptive_keeps_the_research_geometry_s7_4`, `identity_setup_emission_frame_audit`, `lateral_setup_end_to_end`, `layered_framework_owns_the_ladder_w3`, `pencil_tip_float_channel_d1`, `perf_golden_depth_level_geometry`, `perf_golden_sim_metrics`, `pindrill_emission_frame_g_pindrill`, `ramp_reach_clamp_pr8b`, `safe_z_emission_frame_g_safez_local`, `simulation_issue_channel_m1`, `the_test_doors_are_gated_fld0405`, `transform_provenance_fingerprints`, `unified_finish_dropped_band_finding_d1`.
None of them builds a V-bit. Their first panic texts name feeds `NotSet`
fields, adaptive goldens, gate rules and frame audits. My changes to a
shared path are bit-equal for the other cutters: the default
`facet_radius_vectors` returns the values that `facet_push` read before,
and `stamping.rs` adds `cone_tip_lift() = 0.0` for a sampled table. The
benchmark is IDENTICAL. I have no baseline of these binaries at HEAD: the
lead must compare them with HEAD.

## 9. Design versus code

- The design names `vbit_depth_at_half_width`; the code has
  `vbit_height_at_cone_radius`. One function gives both the height at a
  radius and the depth of a groove of half width `r`.
- Edge clear reads the tip from `self.cutter.flat_tip_diameter() / 2`, not
  from a new field.
- `operation_configs::bevel_depth_mm(half, tip_radius)` is piecewise.
- `cone_tip_lift` calls the owner with tip 0 at `r_tip` (bit-equal to
  `r_tip / t`).
- The inlay plug keeps a signed formula (allowed door) because the owner
  clamps at the tip face.

## 10. Breaks

- `VBitEndmill::new` takes 4 arguments: `(diameter, included_angle,
  tip_diameter, cutting_length)`. No default tip and no setter.
- `RadialForm::Cone` / `Form::Cone` is a struct variant
  `{ tan_half_angle, tip_radius }`.
- `chamfer_depth_mm`, `floor_inset`, `bevel_depth_mm` take a tip argument.
- `VCarveParams` and `ChamferParams` have tip fields (`tip_radius`,
  `tool_tip_radius`).
- `MillingCutter::facet_radius_vectors` is a new trait method.
- b3 test rename (section 4).
- Viz `draw_vbit` takes `tip_radius`; `ToolGeometry` has `tip_radius`.

## 11. Open points

1. V7: `tool/vbit.rs` `facet_drop` reports `found` only for a tangency;
   candidate A sets `found` (lead ruling 4).
2. V-carve and chamfer warn through `tracing::warn!` only; they need a
   finding type. Inlay and edge clear have no warning.
3. The tapered ball `facet_push` gap (out of scope).
4. The scan does not see an expression on two lines, or a tangent local
   bound from an expression that does not name a half angle. The scan
   covers core only; a viz scan belongs in `rs_cam_viz/tests`.
5. A chamfer with `chamfer_width + tip_offset < 0` clamps to depth 0 (the
   domain does not reach it).
6. `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`
   (`a_rest_adaptive_skips_the_cleared_levels_and_cuts_only_where_material_stands`)
   fails at line 1314: "a cut at (-2.00, -12.00, -3.000) lies 14.44 mm from
   the material A left; the bound is 4 mm". The test uses a pocket and a
   2D adaptive with an end mill, not a V-bit. It is not in `base_nets`.
   The lead must check it at HEAD.
7. The accidental full core test run (section 8) and its 29 red binaries
   outside the V-bit list: the lead must compare them with HEAD.

## 12. Closing stage (2026-12-11)

### 12.1 Ramp pin experiment (item 1): the hypothesis is not confirmed

Test: `ramp_reach_clamp_pr8b::a_truncated_descent_is_reported_with_its_magnitudes`.
The pin is "4.914". I saved `finish/ramp_finish.rs` to the scratchpad. A
temporary edit after `let raw = waterline_contours(...)` reversed each
contour with a shoelace sign test. I restored the file after each run
(`cmp` equal to the saved copy).

| Run | Contours reversed | Message |
|---|---|---|
| base | none | 619 of 689 points (90 %), up to 4.977 mm, 410.8 mm² |
| neg | signed area < 0 | 623 of 689 points (90 %), up to 5.111 mm, 408.5 mm² |
| pos | signed area > 0 | 637 of 689 points (92 %), up to 4.977 mm, 420.8 mm² |

Each run: `7 passed; 1 failed`. "4.914" does not come back with either
sign. Per the brief, I STOP on this item. The pin is not moved, and
"-3.000" and "-2.352" are not checked. The ring direction alone does not
give the old value. The cause of 4.914 -> 4.977 is open (open point 8).

The other callers of `waterline_contours`:

- `finish/steep_shallow.rs:200`: `opgolden` pins the arms
  `steep_shallow/fresh`, `rest`, `rest_hookup`, `rest_regions`. None of
  them is in the 36 changed arms, so they pass.
- `adaptive3d/clearing.rs:2231`: `opgolden` pins the adaptive3d arms; none
  is in the 36 changed arms. `adaptive3d_emission_byte_parity` is red, but
  the baseline holds it.

### 12.2 The targets that the wide run did not reach (item 2)

The list holds 54 names, not 48. Only 30 names sort after
`unified_finish_partial_clip_finding_c8` in byte order; the other 24 are
earlier targets that the wide run skipped (feature gates and the stop).
`a_face_boundary_spills_into_air_only_r7a` and `r7b` need the feature
`step`. The full gate does not use `step`, so I did not run them.

The run: 52 named targets, features `heavy-tests,research,test-support`,
`--no-fail-fast`, timeout 3000. Result: `error: 4 targets failed`. 48
targets are green. The red targets:

| Target | test result | In the baseline |
|---|---|---|
| `scallop_candidates_m4` | FAILED. 2 passed; 1 failed; 4 ignored | yes |
| `unified_finish_tapered_end_to_end_m21` | FAILED. 2 passed; 7 failed | yes |
| `vendor_lut_sub_1mm` | FAILED. 2 passed; 2 failed | yes |
| `wanaka_e2e_chipload_gate` | FAILED. 0 passed; 1 failed | yes |

No red target is outside the baseline. Note: the list holds `wanaka_*`
test targets. They ran because the brief named each target. No wanaka or
nz_south CLI job ran.

### 12.3 Warnings for an outline inside the tip (item 3)

`tool/vbit.rs` holds two helpers, re-exported `pub(crate)` from
`tool/mod.rs`:

- `warn_outline_inside_the_tip(op, tip_radius)`: "<op>: the outline is
  narrower than the flat tip face of the V-bit everywhere, so the V-bit
  cuts nothing in it".
- `warn_bevel_inside_the_tip(op, tip_radius, chamfer_width, tip_offset)`:
  "<op>: the chamfer width plus the tip offset is not more than the radius
  of the flat tip face of the V-bit, so the tip cuts at the top and makes
  no bevel".

Callers:

1. `ops/vcarve.rs` (V-carve): the old inline warn now calls the outline
   helper. The condition does not change.
2. `compute/execute/curve_engrave.rs` (Chamfer): the old inline warn now
   calls the bevel helper. The condition does not change.
3. `ops/inlay.rs` `inlay_pocket_toolpath_with_cancel` (Inlay pocket):
   new. It warns when the tip radius is > 0, the scan has lines, and no
   move before the floor rings lies below `top_z`.
4. `compute/edge_clear.rs` `clear_edge_walls` (Edge clear): new. It warns
   when the tip radius (`flat_tip_diameter() / 2`) is > 0 and
   `chamfer_width + tip_offset <= tip_radius`.

The inlay plug gets no warning: it always cuts the background, so it
always cuts below the top.

### 12.4 Scan sentry limits and the viz crate (item 4)

The doc comment of `one_vbit_shape_owner_g_vflattip.rs` now states the
limits in a numbered list:

1. A formula split over two lines is not seen.
2. The scan reads core only.
3. A tangent local bound from an expression with no half angle is not seen.

The viz crate holds one V-bit formula: the tool ghost
`rs_cam_viz/src/render/sim_render.rs::draw_vbit` (line 1013). It reads
the door `rs_cam_core::tool::vbit_flank_height`. The `alpha.tan()` in
`draw_tapered_ball_nose` (line 1064) is the tapered ball, not a V-bit.
`toolpath_render.rs:741` and `feeds_speeds.rs:1456` are ramp angles.

### 12.5 Gates after the closing edits

- `--test a_flat_tip_vbit_cuts_a_flat_floor_g_vflattip`: `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.55s`
- `--test one_vbit_shape_owner_g_vflattip`: `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.56s`
- `--test ramp_reach_clamp_pr8b`: `test result: FAILED. 7 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.12s` (the same message, "4.977"; section 12.1)
- `--lib -- vcarve chamfer inlay edge_clear`: `test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 2963 filtered out; finished in 3.59s`
- `clippy -p rs_cam_core --all-targets --features heavy-tests,research,test-support -- -D warnings`: exit 0, no warning.
- `rustfmt --edition 2024 --check`: all edited files pass. No cascade
  (`git status --short -- crates/` shows no new file).
- Benchmark `~/.cache/rs_cam_simperf/vtip/run_02` (profiling build, `BASE=band/wlwin`): IDENTICAL. `job.nc` is `cmp` equal to `run_01`; sha256 `56e83bf2406a77c3c0179d78b1f8094a560b4e1832d8e23d4d13d2b0b03120b6`.

### 12.6 Open points added

8. The ramp pin "4.914" -> "4.977": the ring direction (commit 8d037258a)
   does not explain it (section 12.1). The lead must find the cause before
   a re-pin.
9. A real finding type is owed at four places that now only warn:
   `ops/vcarve.rs` (V-carve), `compute/execute/curve_engrave.rs`
   (Chamfer), `ops/inlay.rs` `inlay_pocket_toolpath_with_cancel` (Inlay
   pocket), `compute/edge_clear.rs` `clear_edge_walls` (Edge clear). This
   replaces the second half of open point 2.
