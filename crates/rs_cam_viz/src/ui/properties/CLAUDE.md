# `ui/properties/` — the inspector: setup, tool, stock, post and op tabs

## Files
- `mod.rs` (`draw`, `PanelEdit`, `ToolpathTab::ALL`: Geometry, Passes, Heights, Linking; `apply_auto_enable`), `panel_apply.rs`, `machine_panel.rs`, `feeds_speeds.rs`, `tab_badges.rs` (`draw_tool_row`), `tests.rs`, `getting_started.rs`, `placement.rs` (`place`), `map_row.rs`, `linking_dressup.rs` (`dv`, `dv_pill`, `dv_opt`, `advanced`), `lineage.rs`, `geometry_tab.rs`, `selection_section.rs`, `model_sim_panels.rs`.
- `toolpath_panel.rs`, the tab host; `toolpath_panel/`: `header.rs`, `issues.rs`, `tabs/{geometry,passes,heights,linking}.rs`.
- `operations/` (an editor per op family, `registry.rs`, `height_diagram.rs`, `validate.rs`), `setup.rs`, `obstacles.rs`, `stock_changes.rs`, `stock.rs`, `pins/`, `tool.rs`, `post.rs`, `pills.rs`, `head.rs`, `shoe_row.rs`.

## Invariants
- Every edit goes through the core command path. A panel door marks the project edited on success. The inspector nests ONCE; width not from tab or content.
- The toolpath panel takes `ToolpathPanelSnapshot` and `ToolpathPanelInputs`: add a field there, not a parameter.
- A finding reaches a panel only as `placement::Finding` via `place`; `field_tab` mirrors the tab predicates. Notes paint only in the `StatusLine` counter.
- Kit rows only (`PropRow`, `components::number`); no raw label/Grid/DragValue/checkbox/`param_grid`; the allow-list of `the_inspector_draws_only_kit_rows_w6` only shrinks. No text over 60 chars.
- The tool editor never invents a measurement. Ramp angle empty = the stock material rule. The stock refit reads core `session::auto_stock_bbox`.
- Never write `show_reach_map` (`registry::set_overlay` does) or `rest_analysis.enabled` (`apply_auto_enable` does). A tooltip keys on the parameter NAME.
- `geometry_tab.rs` writes `EditToolpathSelection`, `UseAsFloor`, `ClearFloorFace` only, never the draft.
- An `OpFloor` op has ONE floor editor, "Bottom height" (`draw_bottom_height`); `OpDrawCtx` has no `floor`. Every heights write goes through `admit_heights_edit`; the refusal is `state.panels.heights_refusal`, not egui memory.
- Feeds rows, pills and envelope read `entry.feeds_memo`; a new input goes in `FeedsInputs`. The context is `SuggestSlots::context(&entry.dressups)`, never one of their own.
- A diagram draws real data or is `OpDiagram::None`.

## Sentries (`cargo test -p rs_cam_viz -q --test <name>`)
bottom_z_pin_note_g_bottompin, height_diagram_drag_prefers_bottom_and_rounds_r5, stock_panel_edit_clears_auto_from_model_r12, every_depth_shows_its_reference_p3_7, a_floor_reference_change_keeps_the_cut_p3_7, the_heights_diagram_fits_f2, one_height_order_rule_for_every_surface_f033, the_bottom_height_row_is_on_the_heights_tab_d6, boundary_controls_always_visible_g_boundaryinherit, depth_beyond_stock_cautions_g_depthstock, the_inspector_nests_once_dc5, inspector_width_is_tab_independent_up4, the_inspector_text_is_bounded_ic1, tabular_data_reads_one_table_ic2, the_geometry_rows_fit_the_inspector_f22, one_place_per_diagnostic_w2b, the_inspector_bad_states_w0, the_inspector_draws_only_kit_rows_w6, the_issue_stack_is_capped_w6, inspector_header_wraps_g_reachwrap, the_head_and_shoe_rows_fit_the_rail_h2, the_help_key_is_the_param_name_ui04, operations_registry_ui05, one_start_from_row_g_startfrom, keyed_pin_panel_reads_the_real_strips_g_pinpanel, pin_editor_and_viewport_p7, the_selection_section_writes_edits_only_p4_3, show_me_frames_the_items_p4_4, a_2d_op_cuts_a_step_face_p4_d, the_panel_feeds_run_once_per_input_f216, side_on_greys_in_control_p6_7, the_hole_rows_show_each_fit_p6_7, the_pocket_open_paths_row_p6_7, add_bore_copies_the_selection_p6_7, the_pocket_open_sides_row_opensides, the_gui_reads_the_session_suggest_door_p29_9.
`--lib`: `g_maxdepth`, `_d3`, `_d7`, `_w2b`, `_w3f`, `p4_d`, `_gt2`, `_gt4`, `_w3h`, `one_hole_is_one_row_re`, `greys_refused_tools_r2`, `_r7a`.

History and reasons: `planning/folder_notes/rs_cam_viz__ui_properties.md`.
