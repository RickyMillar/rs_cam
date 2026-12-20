# Core full gate reds at HEAD 096785660 (measured 2026-12-20)

Command: `scripts/cargo_lane.sh test -p rs_cam_core --features heavy-tests,research,test-support --no-fail-fast --lib --test <each binary below> -- -q`,
run on a clean HEAD tree (the working-tree changes set aside). Only the binaries that failed in the full gate of the
working tree were run, so a red elsewhere at HEAD is not listed.

81 failing tests in 42 binaries. None of them is caused by the work of 2026-12-19/20.

- `_litmatrix_rubbing_floor_clamp`: `ipe_pocket_ships_its_computed_feed_above_the_floor_after_r4`
- `a_body_zone_meets_the_stock_p22_0c`: `a_shank_wider_than_the_cutter_meets_standing_wood`
- `a_buried_project_curve_is_named_w6_5`: `a_curve_under_the_rough_allowance_is_named`
- `a_clearing_cut_holds_the_pass_load_g_adaptpassload`: `a_straight_plunge_entry_is_exempt_only_leaving_its_hole`
- `a_geodesic_arc_end_reads_the_stock_p22f2`: `a_geodesic_arc_end_reads_the_stock`
- `a_larger_rest_consumer_tool_refuses_d53`: `a_larger_rest_consumer_tool_refuses`, `the_read_doors_answer_as_generation_does_g_c`
- `a_project_curve_keeps_within_the_flute_length_p35g`: `the_switch_lifts_the_tool_out_of_the_flute_overreach_p35g`
- `a_rapid_leaves_cut_depth_straight_up_g_adaptrapidlift`: `a_rapid_leaves_cut_depth_straight_up`
- `a_rest_entry_does_not_peck_through_cleared_air_d55`: `a_rest_entry_does_not_peck_through_cleared_air`
- `a_rest_pocket_cuts_only_below_the_prior_floor_g_restlevels`: `a_rest_adaptive_skips_the_cleared_levels_and_cuts_only_where_material_stands`
- `a_sample_states_its_cut_kind_p29_3`: `a_pocket_sample_states_its_cut_kind`, `a_shelf_sample_states_its_cut_kind`
- `adaptive3d_emission_byte_parity`: `contour_parallel_by_area_emission_is_byte_identical`, `contour_parallel_emission_is_byte_identical`, `contour_parallel_flat_emission_is_byte_identical`, `geodesic_adaptive_boundary_emission_is_byte_identical`, `geodesic_adaptive_emission_is_byte_identical`
- `adaptive_plans_every_inset_piece_g_adaptpieces`: `default_cleanup_clears_both_lobes_under_a_helix_entry`
- `crease_own_region_pr6b`: `production_unified_finish_output_is_byte_identical`
- `derived_stepover_pr6a`: `the_ball_control_does_not_move_and_reports_nothing`, `the_claims_stepover_is_the_reach_policy_value_not_the_envelope_rule`, `the_derived_stepover_is_reported_as_a_diagnostic`, `the_per_point_fan_spaces_passes_off_the_tip_whatever_scalar_the_caller_passes`
- `drill_material_plumbing_f016`: `drill_op_carries_hardwood_material_from_stock`, `drill_op_carries_plastic_material_from_stock`, `drill_op_carries_softwood_material_from_stock`
- `every_op_conforms_w4`: `check6_every_schema_default_round_trips_and_every_driver_field_is_refused`
- `every_op_keeps_its_toolpath_g_opgolden`: `every_op_keeps_its_toolpath`
- `every_wide_step_has_a_named_source_p22a`: `every_wide_step_on_the_shelf_has_a_named_source`
- `feeds_matrix_instrument_fm1`: `the_sim_subset_is_the_committed_csv_fm1`
- `folder_maps_name_real_files_f140`: `"session/verdict.rs",`, `every_rs_file_is_on_a_map_f140`
- `fresh_generation_ignores_simulation_b19`: `a_fresh_op_generates_the_same_moves_before_and_after_a_simulation_b19`
- `geodesic_adaptive_keeps_the_research_geometry_s7_4`: `geodesic_adaptive_plans_the_research_geometry`
- `identity_setup_emission_frame_audit`: `identity_setup_adaptive3d_anchors_on_world_stock_top`, `pinned_bottom_z_floors_adaptive3d_plan`
- `lateral_setup_end_to_end`: `a_front_setup_drill_descends_along_local_z_at_the_drawing_coordinates`, `a_front_setup_pocket_cuts_a_two_dimensional_region_in_its_work_plane`, `a_lateral_setup_keeps_the_tool_out_of_its_obstacle`
- `layered_framework_owns_the_ladder_w3`: `region_first_keeps_the_pocket_of_before_w3`, `region_first_keeps_zigzag_trace_and_profile_of_before_w3_2`
- `lib`: `adaptive3d::tests::a_fresh_level_cuts_the_band_of_a_sweep_region_p43`, `adaptive3d::tests::a_slot_narrower_than_the_field_is_cut_to_its_floor_p44`, `adaptive3d::tests::planner_sim_dexel_parity_contour_parallel`, `adaptive3d::tests::planner_sim_dexel_parity_contour_parallel_world_stock_declared`, `adaptive3d::tests::planner_sim_dexel_parity_geodesic_adaptive`, `adaptive3d::tests::planner_sim_dexel_parity_geodesic_adaptive_world_stock_declared`, `compute::simulate::tests::column_deviations_pointwise_against_flat_model`, `feeds::envelope::tests::the_envelope_meets_its_time_budget`
- `one_vbit_shape_owner_g_vflattip`: `no_file_computes_the_vbit_shape_outside_its_owner`
- `pencil_tip_float_channel_d1`: `a_reachable_valley_measures_zero_float_rather_than_staying_silent`, `an_operation_without_centrelines_reports_not_measured`, `an_unreachable_valley_reports_its_float_on_every_surface`, `the_rest_depth_arm_refuses_a_valley_the_cutter_cannot_enter`
- `perf_golden_depth_level_geometry`: `depth_stepped_fingerprints_match_golden`
- `perf_golden_sim_metrics`: `sim_metrics_3d_match_golden`, `sim_metrics_match_golden`
- `pindrill_emission_frame_g_pindrill`: `pin_holes_land_where_the_stock_says_the_pins_are`
- `project_curve_takes_a_lateral_offset_p35f`: `a_split_is_cut_piece_by_piece_with_a_warning_p35f`
- `safe_z_emission_frame_g_safez_local`: `a_negative_stock_origin_does_not_lift_the_retract_plane_above_the_stock`, `a_positive_stock_origin_does_not_put_the_retract_plane_inside_the_stock`
- `scallop_candidates_m4`: `the_arms_are_actually_different`
- `simulation_issue_channel_m1`: `engagement_is_unmeasurable_below_the_fresh_material_floor`, `issue_channel_census_synthetic_2d`
- `the_test_doors_are_gated_fld0405`: `no_product_file_names_a_test_door`
- `transform_provenance_fingerprints`: `arc_raster_full_dressups_fingerprint`, `three_pass_full_dressups_fingerprint`
- `unified_finish_dropped_band_finding_d1`: `an_operation_with_no_bands_reports_not_measured`, `pinned_heights_machine_the_band_and_report_nothing_dropped`, `rim_pinned_heights_drop_the_very_steep_band_and_every_surface_reports_it`
- `unified_finish_tapered_end_to_end_m21`: `ball_unified_finish_cuts_non_shallow_bands_end_to_end`, `ball_unified_finish_semantic_links_survive_transforms`, `ball_unified_finish_spans_and_annotations_stay_valid`, `tapered_region_areas_prove_tip_scale_dials_end_to_end`, `tapered_unified_finish_cuts_non_shallow_bands_end_to_end`, `tapered_unified_finish_semantic_links_survive_transforms`, `tapered_unified_finish_spans_and_annotations_stay_valid`
- `vendor_lut_sub_1mm`: `embedded_count_matches_after_expansion`, `sub_1mm_tapered_ball_softwood_finish_matches`
- `wanaka_e2e_chipload_gate`: `wanaka_back_rough_chipload_still_exceeds_after_auto_fix_o4`
