# `ui/` — the egui surfaces

`../app.rs` draws each surface once per frame.

## Files

- `mod.rs`, `workspace_bar.rs`, `menu_bar.rs`, `status_bar.rs`: the chrome.
- `tokens.rs`: every token (`PATH_OPEN` too); `theme.rs` re-exports it.
- `components/`, `feeds/`, `overlays/`, `properties/`: see each child file.
- `setup_panel.rs`, `toolpath_panel.rs`, `toolpath_row_controls.rs`: the Setup rail and the toolpath rows; `add_menu_offers` calls `LoadedModel::serves`.
- `sim_*.rs`: the Simulation workspace (`sim_cut_chart.rs` the cut heat map; `sim_op_list.rs` "Run order"). The inspector is the verdict line, then ONE `TabStrip`.
- `readiness.rs`, `readiness_panel.rs`, `preflight.rs`: is this safe to cut? `shoe_list.rs`: the dust shoe run sheet.
- `export_wizard.rs`, `pin_wizard.rs` (the only pin editor), `multitool_planner.rs`, `*_modal.rs`, `viewport_overlay.rs`, `view_cube.rs` (logic: `../interaction/view_cube.rs`), `preferences.rs`.
- `actions.rs`: THE table of menus, keys and `shortcuts_window.rs`. R5: Escape keeps the workspace.
- `automation.rs`: the widget record of MCP `get_ui_widgets`. Record at a shared door (`combo`, `menu_button`, `drawer`, `modal`, `Scope`, `TabStrip::automation`). Ids: `planning/ui_flow_review_2026-12-11/stage0_report.md`.
- `pick_bar.rs`: the pick filter bar and the tab editor bar. `click_event` is THE click map. A disabled chip names the core reason; a chip is a view filter.

## Invariants

- The selected toolpath is the default viewport draw set. An eye control stays usable when a hidden selection would draw nothing.
- The Simulation workspace has ONE visible full-run primary. `simulation_request_is_buildable` enables every Run Simulation button; the `AppEvent::RunSimulation` handler refuses through the builder.
- Every sim limit row is a core `CheckRow` from `cached_limit_rows`; no viz match on a limit or state enum (`no_surface_matches_a_limit_p29_10`).
- The pre-flight refuses nothing: check cards, ONE chip row (`danger_counts`), ONE Export button (Danger style while a Machine warning stands, `export_asks_a_click`); no checkbox.
- Feed modulation is ONE stored switch: the `ChoiceRow` `feed_modulation_control` sends `AppEvent::SetFeedModulation`.
- Declutter removes a control, not a duplicate route. An empty queue keeps its "Add toolpath".
- A dependency between ops is ONE gutter line from `dependencies::primary_edges`; no second badge.
- Every verdict word, count and headline comes from `state::freshness::verdict_report`; `verdict.rs` maps the tone.
- A panel draws a field, list, table, menu or message with the kit (`components/`): a field is `PropRow`, a value pick `choice::pick` (2-3 values segmented, more a `DropDown`), a row menu `RowMenu`. Names come from core `ToolConfig::label`, `setup_label`, `op_label`. "⚡" marks a suggested value; never a button face.

## Words (one word, one meaning)

project (not Job); Simulation (not Verification); Alignment pins (not Dowels, Pin setup); Retract height, Feed height = planes, Feed rate = speed; Delete = destroy a row, Remove = out of a set; limit, over limit (not ceiling, exceeding); budget = memory, and the core limit "machine force budget"; Stock corner (not Origin), work zero = the datum; out of date (an edit), not complete (no result); Run order (not Setup & run).

## Sentries (`cargo test -p rs_cam_viz -q --test <name>`)

viewport_draws_selected_only_wp27, pick_mode_picks_by_kind_p4_5, the_simulation_page_is_summary_first_dc6, the_sim_inspector_is_tabbed_ic3, panels_read_the_token_module_up1, ui_string_hygiene, the_inspector_draws_only_kit_rows_w6, connector_reads_edge_state_g_connector, the_dot_becomes_a_ring_in_flight_g_ring, cut_metric_cards_read_the_gate_g_cutcards, the_sim_chart_seeks_on_a_dot_p17, no_surface_matches_a_limit_p29_10, a_job_with_each_finding_exports_and_names_it_on_every_surface_k6, one_verdict_on_every_surface_s1c, escape_never_changes_the_workspace_r5, the_shortcut_window_scrolls_and_lists_each_key_once_s3.

History: `planning/folder_notes/rs_cam_viz__ui.md`.
