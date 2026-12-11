# `compute/` — dispatch, catalogue, configuration, simulation

## Files
- `execute.rs` (`execute_operation_annotated`) + `execute/`: `prologue.rs`, `findings.rs`, `standing_material.rs`, `shared.rs` (`link_ceiling_for`); runners `{layered,territory,height_field,composed,volumetric,rough_3d,curve}.rs`; adapters `{clearing_2d,curve_engrave,drilling,bore,finish_3d,finish_raster,project_curve_chaining}.rs`; `dressup_apply.rs`; `unified_finish_{ring_collapse_g_unifiedcrash,semantic_regions}.rs`.
- `catalog.rs` (registry) + `catalog/{capabilities,cut_spec,entry_contract,registry,schema}.rs`, `catalog/cuts.rs` (`OperationConfig::cuts`, the one filler of `limits::CutFacts`); `operation_configs.rs`, `config.rs` (`height_order`, `DressupConfig`), `stock_config.rs`, `tool_config.rs`, `tool_fact.rs`, `cutter.rs` (`build_cutter`), `transform.rs`, `floor.rs`, `not_set.rs`, `fixture_values.rs` (`test-support`), `geometry_default.rs`, `domain.rs`, `stock_domain.rs`.
- Guards: `model_gouge.rs`, `feasibility.rs`, `edge_clear.rs`, `open_sides.rs`, `obstacle.rs`, `shoe.rs`, `generated_empty.rs`, `validate.rs`.
- Simulation: `simulate.rs`, `sim_prefix.rs`, `plan_carve.rs`, `collision_check.rs`, `source_stock.rs`, `stock_carry.rs`, `stock_change.rs`, `stock_change_apply.rs`, `stock_retention.rs`. Records: `toolpath_stats.rs`, `stats.rs`, `annotate.rs`, `spans.rs`. `alignment_pins/{keying,placement,walls,pattern,hole_sources,setup_notes}.rs`.

## Invariants
- One simulation request, two builders (`ProjectSession::run_simulation`, the GUI); shared decisions live in `simulate.rs`; add the next one there. Both builders carve every enabled result, an empty one too.
- The tool owns its core (`tool::body::CoreZone`); the prefix key hashes `ToolBody::digest`.
- A new op = a registry row + a config variant that derives `OpParams`. The row's `generate` is the dispatch; add no second path.
- The prologue runs first and gives `Prepared`; an adapter does not check again. No op closes an open path with a chord.
- A consumer reads `OperationConfig::capabilities()`, never a `match` on the op type. `cut_rule` and `entry` have no `Default`.
- Runners own the shared stages; a report reaches `GenerationFindings` only by `ctx.record`.
- `OperationConfig::set_floor` is the floor writer; an empty ladder refuses.
- Rest rule = `Capabilities::rest_use`. Session stages run after generation, not in op shapes.
- A dressup's parameters live in its `Option` on `DressupConfig`. An entry number is `feeds::entry_rule::ResolvedEntry`.
- `geometry_default::write_rule_values` is THE geometry default writer; no default without a tool.
- K1: one `ObstacleSet::resolve` and one `ObstacleToolView` serve every reader. A reader skips a `MoveIntent::ObstacleClearance` move by its intent.
- No finding refuses (K6): export warns `safety.cuts_into_model`. G-SIMMEM: the loop holds the cut trace once, by `Arc`.
- R1: a resume cuts `PrefixState` to the `EntryMark` of the first changed entry, last group only.
- `execute/` denies `cast_possible_truncation` and `cast_sign_loss`: use `util::steps` (F195).

## Sentries
`cargo test -p rs_cam_core -q`: `--test every_op_keeps_its_toolpath_g_opgolden` (re-bless with `RS_CAM_BLESS_OPGOLDEN=1` only the ops a change names), `--test every_op_states_its_capabilities_w2_4`, `--test every_op_conforms_w4`, `--lib catalog`, `--test sim_prefix_memo_s5`, `--test a_resume_at_the_first_changed_entry_is_the_cold_run_r1`, `--test a_plan_carve_is_the_simulated_prior_stock_p2`. More: history file.

## Traps
- `BitCutDirection::Straight` is the one straight-flute fact; `ToolConfig::hold_flute_form` writes helix 0 at every write door.
- A config copy patched by session code is a second path: pins reach Pin Drill as `ctx.alignment_pins`.
- `every_op_conforms_w4` check 6 is a known red.
- Never bless the 46 known G-OPGOLDEN rows; diff against `planning/feeds_contract_2026-11-03/opgolden_known_46_rows.txt`.

History and reasons: `planning/folder_notes/rs_cam_core__compute.md`.
