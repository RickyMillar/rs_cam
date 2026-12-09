# `ops/` — the 2.5D and drilling operations

Each op is reached through `compute::execute::execute_operation_annotated` (`pub(crate)`).

## Files

- `mod.rs`, `depth.rs`, `adaptive_shared.rs`: facade, Z-ladder, adaptive helpers.
- `waterline.rs`: constant Z; `chain_links` is the ONE chain rule. Adapter: `compute/execute/finish_raster.rs`.
- `pocket.rs`, `profile.rs`, `face.rs`, `zigzag.rs`: 2.5D clearing (a rest pass is a remaining-stock Pocket). `profile_ring` is the ONE cut ring; tabs measure on it. `face::face_levels` is the ONE Face ladder.
- `drill.rs`, `drill_op.rs`, `drill_metrics.rs`: drilling. `bore.rs`: the Bore helix (a milling op; cut intents, never `EntryHelix`).
- `vcarve.rs`, `inlay.rs`, `chamfer.rs`, `trace_path.rs`, `project_curve.rs`: engraving and curves.

## Invariants

- Pocket, Zigzag, Profile, Trace, Face, Chamfer give Z-free geometry + one level; `compute/execute/layered.rs` steps Z. No per-op public wrapper; a test reads `tests/common/kernels.rs` or `op_fixtures::generated_op`.
- No op takes a chord across a corner: `polygon::offset_polygon` puts arc joins ON the arc (`an_offset_never_cuts_inside_its_corner_p6_0`).
- A pinned Bottom Z is honoured only by `Adaptive3d`, `UnifiedFinish` and `Waterline`; Pocket, Profile, Zigzag, Adaptive 2D and Bore refuse it. See `capabilities().floor_owner`.
- An explicit-depth op diagnoses a cut below the stock bottom; another depth semantic abstains, it does not pass.
- Drill removal uses the supplied `StockCutDirection`, never the Z-pair order. The R-plane is per hole (`DrillHole::retract_z`): clearance over the STANDING material (`drill_hole_columns`), not a pinned Top Z.
- Drill metrics reach the report as `drill_summaries`; gates: `tool_load/`.
- `depth.rs` holds the ONE Z-ladder, `z_ladder` (`floor_ladder` is its 2.5D form): `EvenRedistributed` (2.5D, top excluded) and `ConstantStep` (finishing, top included). Build no third. Each generator picks its `LadderMode`; the registry field `ladder_includes_top` states it per op: change both together.
- Project Curve passes: `project_curve::ladder_passes` on `z_ladder` (remaining stock: `LadderTop::Contact`). No feeds door starts a ladder. `profile::rings_moved_out` is THE ring rule.
- `stock_to_leave_radial` positive leaves material; a collapse refuses (`RadialLeaveRefusal`).
- `Inlay` = pocket V walls only; `InlayPlug` = mirrored plug, start depth `pocket_depth − glue_gap`.
- F195: the folder denies `cast_possible_truncation` and `cast_sign_loss`; a count from a user length goes through `util::steps`, or its `#[expect]` reason names the bound.

## Sentries (`cargo test -p rs_cam_core -q --test <name>`)

drill_op_step3, drill_flip_removal_g_drillflip, a_drill_hole_is_cut_once_g_drilltwice, a_drill_rapid_stays_over_the_standing_stock_p36, a_bore_cuts_the_stated_size_p6_6, project_curve_depth_sign, chamfer_bevel_sits_on_the_edge_g_chamferside, chamfer_inside_edge_bevels_into_the_material_g_chamferinside (6 s), depth_beyond_stock_core_g_depthstockcore, waterline_auto_ladder_is_model_top_to_bottom_r3, waterline_respects_a_vertical_wall_r9, a_helical_waterline_cuts_a_stack_with_one_entry_d69, an_old_waterline_loads_helical_w1b, a_waterline_widens_its_step_on_a_vertical_wall_w2, a_rest_waterline_after_a_rough_widens_its_wall_step_w2, a_waterline_stops_at_the_web_of_a_through_cut_w4, inlay_pocket_and_plug_fit_g_inlaysplit (7 s), vcarve_cuts_nothing_outside_the_outline_g_vcarvelead (7 s), a_pocket_feeds_its_slot_first_ring_unlifted_p23d, profile_on_cuts_on_the_line_p6_3, a_profile_leaves_radial_stock_p35, an_offset_never_cuts_inside_its_corner_p6_0, trace_cuts_beside_an_open_path_p6_2, a_project_curve_ladder_holds_through_the_session_p33, project_curve_passes_read_the_remaining_stock_p35, a_v_pass_ladder_starts_at_the_wood_under_the_v_p35h, project_curve_takes_a_lateral_offset_p35f, a_project_curve_keeps_within_the_flute_length_p35g. Lib: `ops::bore`, `p33`.

History and reasons: `planning/folder_notes/rs_cam_core__ops.md`.
