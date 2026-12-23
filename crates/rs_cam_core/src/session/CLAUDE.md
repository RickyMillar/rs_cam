# `session/` — `ProjectSession`, commands and effects

The one door for state and compute: `ProjectSession::apply(Command)`.

## Files
- `mod.rs` (`ProjectSession`), `command.rs` (registry), `dependencies.rs`, `generation_plan.rs`, `mutation.rs` + `mutation/{config,entities,stock_change,toolpath}.rs`, `builder.rs`, `project_file.rs` (loader, `RETIRED_KEYS`), `save.rs`, `diagnostics_types.rs` (`mod.rs` re-exports it).
- `compute.rs` + `compute/`: `generation.rs`, `simulation.rs`, `simulation_preflight.rs`, `export.rs`, `toolpath_diagnostics.rs`, `measured.rs`, `diagnostics.rs`, `params.rs`, `clip_entry.rs` (THE entry after the clips), `max_depth.rs` (`max_depth_state.rs`), `slot_rows.rs`, `feed_opt.rs`.
- `run_state.rs`, `heights.rs` (THE rules), `selection_status.rs`, `rule_offers.rs`, `tab_layout.rs`, `op_draft.rs` (`draft_toolpath`), `pick_index.rs`, `run_book.rs`, `undo_snapshot.rs`, `verdict.rs`.
- `eval_context.rs`, `cycle_time.rs`, `reach.rs`, `multitool.rs`, `pins.rs`, `pin_report.rs`, `shoe.rs`, `rest_fresh.rs`, `rest_stock.rs`, `auto_stock.rs`, `load_report.rs`, `export_memo.rs`, `envelope_memo.rs` (THE `for_cut` door), `limit_rows.rs`, `result_provenance.rs` (`run_modulation_of`), `emitted_feeds.rs` (`EmittedFeeds`), `stock_change_report.rs`.

## Invariants
- A command returns `Effects`; `Effects.stale` is the stale set. No setter without a command row, no public `*_mut` hatches.
- `ApplyFeeds` is the one Apply-Suggest row (F114). On a tool change `seed_geometry` then `seed_feeds` fill each empty or suggested field; a Manual, AutoCorrect or unstamped value stays.
- S11: generation refuses in this order: stock with no `z`, a depth, the floor, a required tool fact, the feeds.
- An edit invalidates to fixpoint (`invalidate_output_dependents_of_set`). `dependencies::edges` and `generation_plan` are the rules; no surface re-derives them.
- `drop_simulation(cause)`: the one clear; `store_simulation`: the one store, after `release_simulation`. `AdoptResult` refuses a stale revision, `AdoptSimulation` a stale epoch. Every export reads `feed_stage`.
- One stored `FeedModulationSwitch` (`Off`, `CapOnly`, `Full`); a reader matches `mode()`, no `is_on`. `modulate_simulation_trace` runs on the DRESSED path.
- `run_simulation`, `run_simulation_memoized` and `carve_plan_stock` run `budget::estimate::admit` BEFORE `release_simulation`.
- A plan step stores its stock in `plan_stocks`, never in `simulation`. THE prior-stock read is `current_prior_snapshot`.
- A toolpath walk calls `diagnose_toolpath_with_held_trace`, never `diagnose_toolpath_with_trace` in a loop.
- Generation passes `entry_feed_rate()` and the STOCK top (never `heights.top_z`) as the descent ceiling.
- Load: each `RETIRED_KEYS` / `RETIRED_OP_ENTRIES` key refuses; every section but the toolpath and op tables is `deny_unknown_fields`. Match a `SessionError` variant, never the text.
- Heights: every surface reads `toolpath_heights` (`Peek`). A height-order break warns.
- Selection: a model id and a tool id are EXACT. A click goes through `pick_edit` / `click_edit`; `edit_toolpath_selection` is the batch door. `LoadedModel::ray_pick` never builds.

## Sentries
`cargo test -p rs_cam_core -q --test <name>`: `command_registry_completeness`, `one_run_state_for_every_surface_w1`, `mutation_paths_invalidate_alike_p0`, `stale_set_has_one_answer_wp28`, `dependency_edges_are_the_walker_dep1`, `generation_plan_is_the_edge_walk_w0b`, `a_rerun_releases_the_old_simulation_g_simmem`, `one_memory_preflight_for_every_surface_c`, `feed_modulation_has_three_modes_p32`, `one_heights_resolver_for_every_surface_p3_1`, `selection_status_is_memoised_p2_4`, `unset_values_refuse_s11`. Full list: history file.

## Traps
- Read heights, the stale set and the run state from the session query.
- `Peek` on every read but generation: a `Build` on the frame stalls the GUI.
- A new stage goes in `session/compute/`, not in `session/compute.rs`.

History: `planning/folder_notes/rs_cam_core__session.md`.
