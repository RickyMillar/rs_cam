# `diagnostics/` — the unified diagnostic model

`diagnostics::diagnose` turns project state into one typed finding list.

## Files
- `mod.rs`: the `Diagnostic` model and the facade. `diagnose.rs`: the orchestrator.
- `ids.rs`: the stable rule ids. `consequence.rs`: their consequences. `evidence.rs`, `fix.rs`: evidence and auto-fix payloads.
- `supersession.rs`: drops a pre-simulation hint for a measured answer.
- `presentation.rs`: `TABLE`: id to `Anchor` and default `face`.
- `adapters/`: one adapter per source (feeds, generation, model references, preconditions, project, stale defaults, static checks, tool load).

## Invariants

- `None` and `0.0` differ for a measured finding: `None` = not measured, `Some(0.0)` = measured clean. Keep it in every adapter.
- A new rule needs an id in `ids.rs`, written as a row of `diag_ids!` (it emits the const and its `ALL` entry). No ad-hoc string.
- Each row ends `=> <column>`: `warn(Danger::X)`, `INFO` or `NOT_READY` (a missing input); a row with none does not compile; the macro writes `CONSEQUENCES`. `Consequence` has no refusing arm: no finding refuses generation or export.
- An export names each finding that is current, warns and belongs to an emitted op, one time per id and op (`ProjectSession::export_warnings` walks `Gate::ALL`). `Gate::CurrentFindings`, the last, reads the findings of the verdict: a new `warn` id needs no gate. It skips each id that a special gate judges (`Gate::judges`): its no stands. `Gate::NotSimulated` (`export.not_simulated`): one row for all ops with no current simulation, in place of their waiting load rows. `Gate::StatedCutOverLimit` (`export.stated_cut_over_limit`): one per op, the worst row by `rank_cmp`, never for the rubbing floor of an entry cut (`tool_load::groups::stated_row_warns_at_export`). `Gate::FeedAboveStated` (`session::EmittedFeeds::above_stated_warning`), `Gate::FeedHeldAtFloor` (`EmittedFeeds::held_warning`), `Gate::RoughLeftStock`. The `emit.*` ids (`gcode::EmitError::id`) are not rows.
- Supersession: `tool.flute_overreach` / `tool.flute_reach_within` supersede `tool.reach_past_flute` when the trace is fresh; `safety.non_centre_cutting_descent` / `_clear` supersede `safety.non_centre_cutting_plunge`.
- An adapter converts; it does not compute a verdict (the source layer owns it). The tool-kind finding reads `OperationType::tool_refusal`; `compat.tool_kind_cannot_compute` is `NOT_READY` and generation stops on the row kind alone (`run_state::refuses_generation`). An op with no tool gets only the precondition and model-reference findings: THE list `diagnose_toolpath_with_no_tool`. `height_order_severity` is the one plane-order severity. An `Unmodeled` vendor depth gives no finding.
- Every `Diagnostic` has a `face` (at most 60 chars, plain words; `message` keeps the detail) and an `anchor` (`Field { key }`, `Tool`, `Operation`, `Note`, `Project`, `View`). A new id needs a `TABLE` row. A site fills both from `presentation::face`/`anchor` or `face_or_default`; `fit_anchor` turns an unpublished field into `Operation`.
- `TabNote::kind` (`NoteKind`) picks the Profile note id (`geom.tab_placement` = a tab is missing, `geom.tab_even_spacing` = INFO, `geom.profile_loop_split`, `geom.lifted_within_flute`). `geom.rough_left_stock` does not claim the stock of a later toolpath; a place with no drop record does not raise it alone (`LeftStock::stands`).

## Sentries

`cargo test -p rs_cam_core -q --test <name>`: `depth_beyond_stock_core_g_depthstockcore`, `chipload_abstention_cannot_supersede_g_chipgate`, `drill_evidence_wording_d3`, `region_cap_honesty_f3`, `gate_population_vacuity_xvac`, `a_job_with_each_finding_exports_and_names_it_k6`, `one_contact_finding_on_every_surface_p22_0c`, `a_program_with_no_simulation_says_so_g_notsim`. `--lib`: `the_static_check_and_the_generator_refuse_the_same_tools`, `_w1`, `_p37`, `_p44`.

## Do not

- Do not keep a hint beside a measured answer.

History: `planning/folder_notes/rs_cam_core__diagnostics.md`.
