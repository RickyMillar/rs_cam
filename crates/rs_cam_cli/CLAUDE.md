# rs_cam_cli instructions

`rs_cam_cli` owns batch commands, job-file execution, reports, replay and
parameter-sweep entry points. Read root `CLAUDE.md` first and
`../rs_cam_core/CLAUDE.md` for engine/simulation semantics.

`src/`: `main.rs`, `command.rs`, `job.rs`, `run.rs`, `project.rs`,
`suggest.rs`, `sweep.rs`, `variants.rs`, `rough_score.rs`, `nc_replay.rs`,
`smoke.rs`, `memory_budget.rs`.

## CLI contract

- Route mutations and export through the `ProjectSession` command/core doors
  of the GUI. Add no CLI-only semantics, spelling, ladder, cap or default.
- Reports keep core evidence states: current vs stale, measured zero vs not
  measured, planned vs emitted feeds. A missing diagnostic row is absent
  evidence, not a clean verdict.
- G-code: `project --emit-gcode` and `run` take
  `ProjectSession::export_gcode_checked`. No finding refuses and no flag
  overrides one; the header and `summary.json` `warnings` name each finding.
  Only an `EmitError` (`emit.*`) stops the file. Then the run book
  (`export::runbook::build`) goes beside the cut file
  (`the_cli_export_writes_the_run_book_runbook`).
- `summary.json` LISTS a blocked op under `awaiting_prior_stock` and a failed
  one under `generation_errors` (G-FAILEDOP); `per_toolpath` comes in run
  order (setup order, then `toolpath_indices`).
- Generation order: walk `session::generation_plan::plan`. A Simulate step
  carves (`ProjectSession::carve_plan_stock`, one `PlanStockCache` per walk);
  only the closing run simulates (`PlanWalk::carves`, `simulations`).
- Memory: `memory_budget::room()` is measured in `main` before any load;
  `project` runs `admit` on `plan_simulation_need` before the walk and passes
  the room to every simulation and carve
  (`a_run_over_the_memory_limit_is_refused_c`).
- The cell size is the project's stored value; `--resolution` overrides it via
  `SetSimulationResolution` (`summary.json` says `override`); a cell too coarse
  for the rest refuses with `ProjectSession::rest_resolution_refusal`.
- One vocabulary across `job` TOML, `run` and MCP: a tool type is `ToolType`'s
  serde token. Job tool facts take the project-file forms; a bare value and
  `non_centre_cutting` refuse (`check_job_tool_facts`).
- Machine profiles come from `io::machine_library`. Only `nc-time` with no
  `--machine` keeps `shapeoko_xxl_ricky_tuned` (`nc_replay.rs`).
- A job `[[operation]]` reads the W5 schema: `type` is the registry token,
  other keys outside `OperationDef::JOB_KEYS` are schema parameters,
  `[operation.dressups]` holds `DressupConfig::FIELD_DEFS` names. A job op is
  the core draft (`ProjectSession::draft_toolpath`); an unset key keeps the
  draft value; `parse_job_file` refuses an unknown key. `selection`,
  `boundary_selection` go through `EditSelection`, `boundary` through
  `SetBoundaryConfig`, `floor` through `SetToolpathFloor`.
- `suggest`/`project` limit rows come from `ProjectSession::limit_rows`; feeds
  lines from `ProjectSession::emitted_feeds`; the modulation from
  `ProjectSession::run_modulation_of`. `--feed-modulation` sets the ONE stored
  switch (`ProjectSession::feed_modulation`) via `Command::SetFeedModulation`
  (`settle_feed_modulation`). `--apply-suggest` applies `Command::ApplyFeeds`.
- `shipped_power` is a default cut, not the cut of the op; `point_source`
  names each value's source.

## Verification and sweeps

- Dev test: `cargo test -p rs_cam_cli -q`.
- Sweep: `cargo run -p rs_cam_cli -- sweep job.toml --param X --values "..." --output-dir out/`.
  Sweep fingerprints live in core; keep them aligned. Tools:
  `toolpath_stress_test/agents/`.
- `variants` (`variants.rs`): the prefix generates ONCE, each variant runs on
  a CLONE, the tail changes through session commands only; walk and report
  are those of `project`. `--deviations` uses the ONE mesh model the
  simulated toolpaths name. `incomplete` is not an error exit. Sentries:
  `--test variants_share_one_prefix`, `--test a_failed_operation_is_listed_not_dropped_g_failedop`,
  `--bin rs_cam_cli variants`; core `--test checkpoint_deviations_use_the_stated_model_g_devmodel`.
- Check a CLI capability claim against `FEATURE_CATALOG.md` and current core.

History and reasons: `planning/folder_notes/rs_cam_cli.md`.
