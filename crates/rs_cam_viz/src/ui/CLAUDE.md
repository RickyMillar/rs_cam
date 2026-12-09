# `ui/` — the egui surfaces

Every panel, modal and workspace. `../app.rs` calls the `draw` of each surface once per frame.

## Files

- `mod.rs`, `workspace_bar.rs`, `menu_bar.rs`, `status_bar.rs`: the chrome.
- `tokens.rs`: every token (`PATH_OPEN` too); `theme.rs` re-exports it.
- `components/`, `feeds/`, `overlays/`, `properties/`: see each child file.
- `setup_panel.rs`, `toolpath_panel.rs`, `toolpath_row_controls.rs`: the Setup rail and the toolpath rows; `add_menu_offers` calls `LoadedModel::serves` for each model.
- `sim_*.rs`: the Simulation workspace (`draw_trace_badge`; `sim_cut_chart.rs` the cut heat map on the kit; `sim_op_list.rs` "Setup & run"). The inspector is the verdict line, then ONE `TabStrip`: Metrics, Warnings, Navigate, Project.
- `readiness.rs`, `readiness_panel.rs`, `preflight.rs`: is this safe to cut? `shoe_list.rs`: the dust shoe run sheet (Readiness and the export wizard).
- `export_wizard.rs`, `pin_wizard.rs` (the only pin editor), `multitool_planner.rs`, `*_modal.rs`. `import_modal.rs`: a number reads the file again on commit only (`committed_number`; draft in `state.panels.number_drafts`).
- `viewport_overlay.rs`, `view_cube.rs` (logic: `../interaction/view_cube.rs`), `automation.rs`, `shortcuts_window.rs`, `preferences.rs`.
- `pick_bar.rs`: the pick filter bar and the tab editor bar. `click_event` is THE click map. A disabled chip names the core reason; a chip is a view filter.

## Invariants

- The selected toolpath is the default viewport draw set. An eye control stays usable when a hidden selection would draw nothing.
- The Simulation workspace has ONE visible full-run primary. Every Run Simulation button is enabled by `simulation_request_is_buildable`; the `AppEvent::RunSimulation` handler refuses through the builder.
- Every sim limit row is a core `CheckRow` from `cached_limit_rows`; `role_of_tone` is the one colour map, `CheckRow::worse_than` the one rank; no viz match on a limit or state enum (`no_surface_matches_a_limit_p29_10`, allow-list empty). Span help is core `DebugSpanKind::help`.
- The pre-flight refuses nothing: check cards, ONE chip row (`danger_counts`), ONE Export button (Danger style while a Machine warning stands, `export_asks_a_click`); no checkbox.
- Feed modulation is ONE stored switch: the `ChoiceRow` (`feed_modulation_control`, text from core `FeedModulationSwitch::label`) sends `AppEvent::SetFeedModulation`. The feeds line is `properties::draw_emitted_feeds_line`.
- Declutter removes a control; it does not hide a duplicate route. An empty queue keeps its "Add toolpath".
- A dependency between ops is ONE gutter line from `dependencies::primary_edges`; no second badge.
- egui 0.36 with `egui_plot` 0.37; the two differ on purpose. Charts use the kit (`components/chart.rs`, `histogram.rs`); only the readiness scatter (`readiness_panel.rs`) uses `egui_plot`.
- A panel draws a field, list, table or message with the kit (`components/`).

## Sentries (`cargo test -p rs_cam_viz -q --test <name>`)

viewport_draws_selected_only_wp27, pick_mode_picks_by_kind_p4_5, the_simulation_page_is_summary_first_dc6, the_sim_inspector_is_tabbed_ic3, panels_read_the_token_module_up1, ui_string_hygiene, the_inspector_draws_only_kit_rows_w6, connector_reads_edge_state_g_connector, the_dot_becomes_a_ring_in_flight_g_ring, cut_metric_cards_read_the_gate_g_cutcards, the_sim_chart_seeks_on_a_dot_p17, no_surface_matches_a_limit_p29_10, a_job_with_each_finding_exports_and_names_it_on_every_surface_k6.

History and reasons: `planning/folder_notes/rs_cam_viz__ui.md`.
