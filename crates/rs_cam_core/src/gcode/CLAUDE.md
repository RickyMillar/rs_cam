# `gcode/` — G-code generation and post-processors

Turns a `Toolpath` into bytes. The builders are `program_builder::build_single`,
`build_phased` and `build_multi_setup` (the last two with a `_with` variant); then
`gcode::emitter::emit_program`. B18: a snippet resets the builder position; the next rapid is
Z-first, and in a setup with an obstacle the toolpath starts at the plane (`a_snippet_join_rises_to_the_plane_b18`).

## Files

- `mod.rs` — the facade and the export configuration. `ir.rs` — the program IR.
- `program_builder.rs` — builds a `Program` from `Toolpath` inputs.
- `modal.rs` — the modal state the builder tracks.
- `emitter.rs` — renders a `Program` to bytes with a `PostDefinition`.
- `post.rs` — the post definition and the `Rpm`/`Feedrate`/`SafeZ` that `Statement` holds (F005: a builder uses `from_toolpath`, a TOML the checked `new`).
- `wizard_overlay.rs` — the per-export overrides the wizard supplies.

## Invariants

- `program_order` is THE order of a program: setup order, then each setup's `toolpath_indices` (a reorder
  moves only those); `arrange_phases_by_setup` and the run book (`export::runbook`) read it.
- The datum decides Z zero: `StockTop` is Z0, a flipped setup zeroes to the presented top; export consumes the setup datum.
- A post-processor is data, not code. Add a `PostDefinition` row, not a
  branch in the emitter. F090/F034: `tool_change` is required and an unknown post key refuses.
- `PostFormat::from_token` reads only the `to_token` spellings; an unknown `[job.post] format` refuses (no GRBL fallback).
- W2.5, P30-1: every session door fills `GcodePhase::feeds` with the record of the slot it emits
  (`ProjectSession::emitted_feeds`); its `header_lines` follow the label (stage, cutting feeds, entries). It states, never refuses.
- F067: ONE door, `ProjectSession::export_program`: the K6 warnings (`export_warnings`), `emit_checked`, the
  machine-safety pass, then the rapid rewrite, from the SESSION post config; `emit_checked` alone is for the
  session-less job file. K6 (ruling Q6): no finding refuses and no override exists. `EmitError` (inch units,
  bad feed, controller compensation; `EmitError::id`, `emit.*`) is the only refusal. Each `ExportWarning`
  prints one header comment after `Statement::Preamble`: `WARNING <danger> <id> <toolpath>: <face>`; no
  warning, no line. Two findings of one id and op share one row and one line. Ops with no current simulation share the one
  row `export.not_simulated` (`ExportWarning::not_simulated`); `cli job` prints the same row for all its ops. F051: destructure `LoadPolicyOutcome { advisories }` with no `..`.
- F121: the freshness rule and the load-report builder are `ProjectSession` methods (`sim_trace_is_fresh(_for)`,
  `build_tool_load_report`, in `session/compute/measured.rs`). `strip_comments` (`mod.rs`) is the one comment stripper; the validator reads it.

## Sentries

`cargo test -p rs_cam_core -q --test <name>`: `gcode_phase0_capture`, `post_format_round_trip_p1`,
`export_honors_coolant_p0d1`, `export_datum_setup_frame`, `gcode_validator_baseline`,
`one_export_door_runs_every_check_f067`, `a_program_with_no_simulation_says_so_g_notsim`, `a_job_with_each_finding_exports_and_names_it_k6`.

## Do not

- Do not emit a retract plane from a local Z frame. `origin_z` above the
  stock top puts the plane inside the stock (G-SAFEZ-LOCAL).
