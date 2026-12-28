# `budget/` — the memory budget, the job guard, the estimators, the grid caps

Plan: `planning/memory_budget_2026-10-01/PLAN.md` (B1, B2, B3, B5).

## Files

- `mod.rs` — `MemoryBudget` (`limit_bytes: None` = no limit), `MemoryLimit`
  (the configured value), `MemoryRoom` (budget, idle baseline, system RAM; item C), `StopReason`,
  `parse_byte_size`, `format_bytes`, `format_exact_size`, `system_memory_bytes`, `DEFAULT_SYSTEM_FRACTION`.
- `guard.rs` — `BudgetGuard`: one per job, shared by `Arc`. The cancel flag,
  the first stop reason, a rate-limited RSS probe. Implements `CancelCheck`.
- `runaway.rs` — `RunawayRule`, the rise test after a stop (CLI exit only).
- `estimate.rs` — the formula R term by term (`SimulationEstimate`; `dexel_cell_bytes` = `DexelGrid::column_bytes`, the W2.2 ray cell, without the overflow pools), the preflight,
  `largest_cell_that_fits`; R1: `SimulationLoad::prefix_snapshot` books a stored S5 snapshot (the trace + one grid); row 48: `model_copy_bytes` books the deviation models that a `Viewer` run holds moved; item C: `admit` (THE preflight of every surface; item D stride, never the grid), `Admission` (every run and carve takes one), `PreflightJob`, `PreflightRefusal::describe` (THE sentence); item A: `index_stride_floor` (no vertex id past `u32`), `RefusalLimit::SystemMemory` (O2: no limit, a need past the RAM refuses).
- `grid.rs` — the ONE source of every dexel grid cap (`GridCapRole`,
  `capped_cell`) and the dexel rounding (`grid_cells`).
- `settings.rs` — the `[memory] limit` text, shared by the file and the CLI
  flag. The flag overrides the file. The file itself is `crate::settings`.

## Invariants

- `DEFAULT_SYSTEM_FRACTION` is `Some(0.5)`: operator ruling 2026-10-02,
  half of the system RAM. No limit is a valid state, never an error.
- Every per-element size is `size_of` of the real type. Do not type a byte
  count. Cite the source file of each term in its doc.
- A budget never coarsens a simulation grid silently. It acts through the
  preflight refusal and the guard; the grid caps stay budget-free. `Admission::unbudgeted` and `MemoryRoom::UNLIMITED` are test values (scan sentry `one_memory_preflight_for_every_surface_c`).
- Item A: the simulation grid has no cap; the preflight decides. The policy caps (8 M, 4 M,
  16 M `TransientGrid`) are named values, each a stated debt; `a_simulation_grid_takes_the_cell_it_asks_for_a16m` pins them.
- The guard stops a job only when the process crosses the limit during the
  job; the first writer of the flag owns the reason. A set flag with no
  reason reads as `StopReason::User`.
- An `&AtomicBool` algorithm reads `guard.flag()`; `guard.watch()` polls the
  probe for it. `interrupt::FlagCancel` adapts a flag to `CancelCheck`.
- R1: a surface that stores an S5 snapshot books it (`with_prefix_snapshot(true)`); one that does not store does not. `SimPrefixCache::admits` counts each kept grid at full cost (`held_stock_bytes`).
- The same request gives the same number on every surface. `SimReads` is part of the request: only `Viewer` books the display terms (`SimReadsKind::builds_display`), so the CLI (`Batch`) shows a lower number than the GUI.
- No `unsafe`, no libc: platform reads use `memory-stats` and `sysinfo`.

## Sentries

- `cargo test -p rs_cam_core -q --test memory_budget_core_b1_b2_b3`, `--test one_memory_preflight_for_every_surface_c`, `--test a_simulation_grid_takes_the_cell_it_asks_for_a16m`
- `cargo test -p rs_cam_core -q --lib budget::`, `--lib session::rest_stock::tests` (the one `Auto` rule).
