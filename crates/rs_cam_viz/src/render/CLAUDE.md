# `render/` — the wgpu draw pipelines

Every viewport pipeline. The entry point is `render::mod`, called from `app/viewport.rs`.

## Files

- `camera.rs`: `CameraPose`, `basis`, `orbit_about`, `zoom_toward`, `pan_pixels` (`world_per_pixel`), `preset_pose`, `frame_pose` (F20: the fit inside the free rect, `FitFrame`).
- `toolpath_render.rs`, `sim_render.rs`, `stock_render.rs`, `mesh_render.rs`: the content pipelines; `grid_render.rs`, `fixture_render.rs`, `height_planes.rs`: reference geometry.
- `mesh_render.rs` `FaceMeshVertex` (28 B: position, normal, `face_id`), `face_mesh_gpu_data`: the STEP face pipeline. The colour is the face state word + the palette uniform; the buffer holds no colour.
- `colors.rs`: every colour constant. A selection colour is its UI token / 255 (`token_rgb`). `face_palette`: the `FACE_SLOT_*` slots the face WGSL reads (`face_shader_reads_the_palette_slots`); `MODEL_SURFACE`, `HEADLIGHT_VIEW` (`render::headlight_dir`), `LIGHT_SKY`/`LIGHT_GROUND` in `MeshUniforms`.
- `mod.rs`: the facade. `hover_lines` and `tab_lines` (`TAB_AUTO`, `TAB_HAND`, `TAB_DRAGGED`): each its own buffer, drawn after the drawing; tab marks draw with the curves off too.
- `sim_render.rs` `ToolBodyDraw` (from `MountedBody::zones`, the one builder of the tool panel and the sim tool mesh; pin `the_drawn_body_is_the_zone_table_p22_0c_5`), `head_draw_parts` (core `part_spans`).
- `upload_cache.rs`: content-addressed upload keys. `outline.rs`: the `R32Uint` ID pass (slot = draw instance), the outline draw, `IdReadback`.
- `gpu_safety.rs`: buffer size guards; `offscreen_bytes` + `log_offscreen_budget` (a log, not a gate).

## Invariants

- A colour belongs in `colors.rs`; no literal colour in a pipeline. Only `colors.rs` makes an `Rgb`.
- Every upload goes through `upload_cache.rs`. `refresh` is the one compare-then-rebuild guard; it takes a `SlotInputs` value.
- Check a buffer against the device limit before you create it. The translucent solid stock draws LAST, depth read-only. The reach overlay (`reach_mesh_pipeline`) replaces the draw of its own model only.
- MSAA: one `sample_count` field feeds every scene pipeline and target; the blit stays single-sample. A mismatch fails at pass time; `render_headless_frame` covers it.
- The face pipeline needs a fragment storage buffer: Vulkan, Metal or DX12 (no GL). Only `app/gpu_upload/face_state.rs` writes its words.
- `LineUniforms` is 112 B. `frame_set` gives six groups: only plain and dimmed (grid, toolpaths) have `edge_tol` 0. Quads (`vs_wide`, widths `tokens::LINE_*_PX`): model edges and wireframe (`wide_edge_line_pipeline`, no depth write), `selection_lines`, `hover_lines`, `tab_lines`; drawing, grid and moves stay `LineList`. A quad lifts toward the eye by `wide.w` (`OUTLINE_FOLD_PX`).
- A move draws and picks through `toolpath_render::move_draw_points_into`: an arc walks core `linearize_arc_into`.

## Sentries (`cargo test -p rs_cam_viz -q --test <name>`)

render_pipelines_headless_g_pipesmoke, reach_overlay_p5, translucent_stock_and_reach_draw_order_r7, viewport_draws_selected_only_wp27, an_arc_move_draws_on_its_arc_r_arc, the_selection_colours_live_in_colors_p4_4, panels_read_the_token_module_up1 (arm 5: no literal colour), a_hover_rewrites_face_state_not_the_mesh_d3.

## Do not

- Draw cost scales with the drawn toolpath count. `ui/` decides the draw set.

History and reasons: `planning/folder_notes/rs_cam_viz__render.md`.
