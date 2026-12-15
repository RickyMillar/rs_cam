# `state/` — GUI state

The view-side state; the core owns the project, so it is not an alternate data model. Entry: `state::AppState`.

## Files

- `mod.rs`: `AppState`. `session` is private: read `session()`; write only `apply` (stamps `Effects.stale`, raises the sim flag, logs a refusal), `replace_session`, `start_job`; `split_mut` gives disjoint borrows.
- `freshness.rs`: `FreshnessState` and `SimFreshness`, both DERIVED, never stored; `toolpath_lineage_reply`.
- `stale.rs`: the one place the GUI stamps `stale_since` from a core answer.
- `toolpath.rs`, `toolpath/`: the toolpath rows and catalogue entries. `ToolpathEntry.tool_id` is `Option` (an op with no tool).
- `simulation.rs`, `job.rs`, `runtime.rs` (`ReachSurface`): sim, job lanes, runtime. `FeedsMemo::refresh` is the one `feeds_result` writer. `SimulationState::cached_limit_rows` holds core rows (`ProjectSession::limit_rows(..).verdict()`), built once per `LoadReportStamp`. `ToolpathRun` is the run and its result as one value; `status()` derives `ComputeStatus`.
- `simulation/`: `playback_state.rs`, `issue_triage.rs`, `semantic_trace.rs`, `force_field.rs` (`field_top` only; `CutMetricSet::force_plane` comes from `ProjectSession::force_plane` once per load report). `viewport_input.rs`: `DragState`, on `SelectionUi::drag`.
- `camera.rs`: `CameraState`; the pose is private, `pose()` reads, the methods write (`CameraWrite::Instant` or `Eased`; `advance` once per frame).
- `viewport.rs`: `drawing_draws`. `overlays.rs`: dock and legend state, `ModelVisibility`.
- `selection.rs`: the tree focus `Selection`; `focus()` reads, `set_focus()` writes (`FocusChange`).
- `selection_highlight.rs`: the report the viewport colours, `ReportDetector`, `HoverDetector` (the one hover slot; THE rule `hover_target`), the note keys, open path marks.
- `pick.rs`: `SelectionUi`; one `ViewportMode { Pick, Tabs }` at a time (by type); THE end rule `end_pick_off_focus` (O2: it ends a mode off the focus, starts none); `face_feedback`; Geometry tab state (`offers_for`, `row_hover`, `list_filter`); `PickFilter::effective_kinds`, `cut_kinds`, `held_kinds`.
- `tab_edit.rs`: `tab_layout` per toolpath revision, `TabMarksDetector`.
- `history.rs` (undo; `rebind_bore` after a redo), `wizard.rs`, `multitool_planner.rs`.
- `panels.rs`: panel drafts (`number_drafts`: the value in flight of `committed_number`). `app_settings.rs`, `pin_view.rs`, `shoe_plan.rs`. `display_frame.rs` (`drawing_plane_z`, `item_display_point`, `selection_frame_bounds`); `state/` imports no `interaction/`.

## Invariants

- `last_run` marks the last accepted run; it pairs with `has_results()` except in `SimFreshness::Released`. A cancel or a failure keeps it.
- Every run captures the cut trace. `save_cut_trace` decides the FILE only.
- `SimulationPlayback::scrub_stock` is the one owner of an open scrub request; `release_live_stock` drops it.
- Freshness is derived. A stored freshness flag drifts from the core answer.
- `AppState::simulation_is_stale` is the ONE door onto simulation freshness: core inputs, never the counter.
- A panel draft with CONTENT lives here, not in egui temporary memory. A view toggle or a drag index may stay in egui memory, named with a reason.

## Sentries

`cargo test -p rs_cam_viz -q --test <name>`: `freshness_surfaces_g_freshrender`, `connector_reads_edge_state_g_connector`, `effects_are_stamped_wp19`, `load_requests_only_25d_regen_g_loadregen`, `panel_drafts_leave_egui_memory_ui09`, `the_tab_editor_writes_one_step_per_act_p4_6`, `the_panel_feeds_run_once_per_input_f216`. Lib: `a_second_frame_builds_no_force_field_p29_10`.

History and reasons: `planning/folder_notes/rs_cam_viz__state.md`.
