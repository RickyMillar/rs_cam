# `stock/` — the stock data model and the cut record

Entry for an operator answer: `stock::sim_triage::SimulationTriage`.

## Files

- `mod.rs`, `dexel.rs`: facade and tri-dexel data types (`LatticeWindow`, `ToolpathCell`, `union_cut_height_above`).
- `simulation_cut.rs` + `simulation_cut/`: the cut trace, assembly, reports.
- `sim_triage.rs`: "what should I act on?" (`DedupKey::group`: a group load finding is its own entry). `sim_measurability.rs`: can it be measured?
- `collision.rs`: three-state `HolderCollisionCheck`, `check_collisions*` (`MountedBody` zones via `ZoneProbe::on_mesh`), `RapidClearanceCheck` = the rapid arm only. `contact.rs`: THE contact kernel `zone_contact` / `zone_top_at` (`ContactSolid`: dexel stock, `ModelMesh`), `StockContactCheck` (`SHIPPED_RULE` = pre-move, `DiscSweep` = in-move), `WalkChecks::mounted`, `drill_flute_overreach`, `flute_top_zone`. `radial_profile.rs`: the LUT.
- `stock_mesh.rs`, `dexel_mesh.rs`, `dexel_mesh_mc.rs` + `dexel_mesh_mc/`: mesh extraction; colours: `export/`.
- `material_slot.rs`: material slots. `cut_as.rs`: `CutAs`. `standing_islands.rs`: THE walk of material above a target and its islands.
- `dexel_storage_tests.rs`: storage sentry.

## Invariants

- W2.2 ray storage: a grid cell is one 12-byte segment with a tag in the slot byte; a ray of 2+ segments is a run in the overflow pool of its band of `BAND_ROWS` rows (the ONE row partition, defined here). Only `RayCell::kind` decodes and `store` encodes; compare grids by `rays_eq` / `rays()`, never by storage.
- A vertex id is `stock_mesh::vertex_id` (checked, never `as u32`); a build past `u32` is `overflow_mesh` (empty, one warning).
- `DexelGrid::from_bounds` has no cell cap: the preflight decides. A transient generation grid takes `GridCapRole::TransientGrid.capped_cell`.
- A `NotMeasurable` metric must abstain. Collision detection stays enabled.
- On every summary field `None` = not measured, `Some(0.0)` = measured zero. Never publish `None` for a measured zero.
- The air-cut threshold reads `air_cut_pct_of_total_runtime`, not the cutting-time denominator. The air / low split is `SimulationCutSample::radial_engagement_class`.
- `average_engagement` is comparative, not a pass or fail; a non-flat tool uses the engaged radius.
- In a cascade, `claims_reference` must be `machined_stock`. Re-simulating stales no toolpath; regenerate the rest ops after.
- Only a union writes a `MaterialSlot` (0 = stock); it never merges two. A slot `>= MATERIAL_SLOT_CAPACITY` is a storage tag; every grid door refuses it. `DexelGrid::machined`: only `lower_conservative_top` sets it.
- `SimulationCutArtifact.trace` is an `Arc` SHARED with the result: pass `Arc::clone`, never a deep copy.
- `crosses_standing_material`: a stepped op is read against its realised step + one cell (`commanded_step_mm`), never its median bite.
- `rough_leaves_islands`: target = `adaptive3d::intended_floor_grid` (never a copy) eroded by the tool disc; no centre in reach = not compared; `cell > stock to leave` abstains.
- Rapids test the zones above the flutes; a zone above the flutes no wider than the envelope is shadowed.

## Sentries (`cargo test -p rs_cam_core -q <args>`)

- `--lib -- storage_tests`; `--test material_per_segment_s1`, `--test added_material_cuts_as_stock_s6`, `--test measurability_abstention_r8`, `--test narration_denominator_and_hints_d7`, `--test air_cut_one_time_base_g_airdenom`, `--test engagement_denominator_m3`, `--test a_fresh_stock_pass_at_its_own_depth_is_not_an_overcut_g_overcutref`, `--test a_link_through_stock_is_flagged_g_linkplough` (`link_cuts_stock`), `--test a_rough_island_above_the_stock_to_leave_is_flagged_g_roughcov`.
- `--test rapid_check_catches_real_side_strikes_g_rapid6497`, `--test rapid_check_catches_shallow_plunges_g_rapidplungetol`, `--features test-support --test one_contact_finding_on_every_surface_p22_0c`, `--test a_body_zone_meets_the_stock_p22_0c`.

History and reasons: `planning/folder_notes/rs_cam_core__stock.md`.
