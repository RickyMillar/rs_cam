# `controller/` — the bridge: a UI intent to `ProjectSession`, and the worker result back

## Files

- `../controller.rs`: the type, the apply path, the plan progress accessor, `PlanResolutionConfirm`.
- `events/`: handlers by area (compute = the plan driver, model, toolpath, simulation, planner, preferences, undo, pins = the one pin-edit door, `model_faces.rs`, `model_pick_index.rs`, `run_book.rs`).
- `generate_all.rs`: the plan's state (steps, outcomes, progress, sink). The ORDER is core's (`session::generation_plan::plan`).
- `web_host.rs` (feature `web`): the controller half of the undo of `web/undo.rs`.
- `io.rs`: project open, save, import (`open_import_dialog`, `edit_import_dialog`, `confirm_import_dialog`; `set_model_import_options` is the fourth refresh door). No door here fits the stock. Only `open_job_from_path` builds `VizError::ProjectLoad`; every other core refusal is `VizError::Session`.
- `tests/` (`tests/mod.rs` = shared fixtures); beside it the `*_g_*.rs` sentries, `results_parity_tests.rs`, `workflow_tests.rs`.

## Invariants

- `handle_add_toolpath` builds the op with core `draft_toolpath`; no op is built here. With no fitting tool it adds the op with no tool and one Warning toast.
- One undo step per act (`push_act_step`, `edit_drawing_ledger`). `TogglePick` / `AddPick` ask core `click_edit`; a `RemovePick` answer is no edit.
- The view mirrors `Effects`: use `Effects.stale`, never a narrower answer. Every controller and MCP write takes `AppController::apply`; it re-points the view copy of each toolpath in `Effects::modulated` (`mirror_modulated`). `set_feed_modulation` is the GUI and MCP door of the switch; core reads the mode (`FeedModulationSwitch::mode`).
- A focus write takes `AppController::set_focus`. `discharge_panel_side_effects` shows each `PanelSideEffects.notes` entry as an Info notice.
- An edit marks the viewport simulation out of date and keeps it. Only Reset clears it. Findings read empty evidence while the result is out of date.
- A GUI `Job` (`process_model_faces`, `process_model_pick_index`, the tier-map preview) sets `AppState::job_run`; only `deliver_gui_job` clears it. The run book (`submit_run_book`) takes no row and clears none.
- Generate is a PLAN over the dependency edges; core owns its order. Do not make it one pass or re-derive the walk. A `SimulatePrefix` step carves (`submit_plan_carve`); only its own `ComputeMessage::PlanCarve` closes it, through `Command::AdoptPlanStock`; a simulation closes only `SimulateAll`.
- Trap: the plan advances by DIRECT CALL from `drain_compute_results`. An `AppEvent` step waits for a painted frame, which a parked compositor never gives (a 137 s stall).
- One plan at a time: `process_auto_regen` returns early while one runs, an edit cancels it, a blocked submit never toasts. An automatic submit skips a not-ready op through `automatic_submit_skip` (core `skips_automatic_generate`); the explicit target refuses.
- The session holds the only post config: read `session.post_config()`, write `Command::SetPostConfig`. The Post panel edits a one-frame copy (`properties::commit_post_edit`).

## Sentries

- `cargo test -p rs_cam_viz -q --lib` with `g_genplan`, `g_rapidframe`, `g_cachekeys`, `g_devframe`, `g_holderstate`, `pin_edit_one_door_p5`, `d11`, `p4_7`, `p4_8`, `p4_9`, `p4_d`, `f096`, `g_roughcov`, `a_model_change_in_the_panel_drops_the_lost_picks_r7b`, `only_its_own_carve_closes_a_prefix_step_p2`, `run_book_runs_on_the_job_lane_runbook`.
- `--test <name>`: `model_refresh_invalidates_results_g_rescalestale`, `apply_contract_a3`, `effects_are_stamped_wp19`, `generate_all_fixpoint_parity`, `feeds_apply_drops_result_n13`, `a_no_op_feeds_apply_stales_nothing_b19`, `one_apply_feeds_funnel_for_every_surface_f114`.

History and reasons: `planning/folder_notes/rs_cam_viz__controller.md`.
