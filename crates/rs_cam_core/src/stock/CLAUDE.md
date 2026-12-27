# `stock/` — the stock data model and the cut record

Entry: `sim_triage::SimulationTriage`.

## Files

- `mod.rs`, `dexel.rs`: data types (`LatticeWindow`, `ToolpathCell`, `union_cut_height_above`).
- `simulation_cut.rs` + `simulation_cut/`: the cut trace.
- `sim_triage.rs`: what to act on (`DedupKey`: a cut group or a setup is its own entry). `sim_measurability.rs`.
- `collision.rs`: three-state `HolderCollisionCheck`, `check_collisions*` (`MountedBody` zones via `ZoneProbe::on_mesh`), `RapidClearanceCheck::verdict` = the rapid arm only. `contact.rs`: THE contact kernel `zone_contact` / `zone_top_at` (`ContactSolid`: dexel stock, `ModelMesh`), `StockContactCheck` (`SHIPPED_RULE` = pre-move, `DiscSweep` = in-move), `WalkChecks::mounted`, `drill_flute_overreach`, `flute_top_zone`. `radial_profile.rs`.
- `stock_mesh.rs`, `dexel_mesh.rs`, `dexel_mesh_mc.rs` + `dexel_mesh_mc/`: mesh extraction.
- `material_slot.rs`, `cut_as.rs`. `standing_islands.rs`: THE walk of material above a target, and `measure_thin_wood`.

## Invariants

- W2.2 ray storage: a grid cell is one 12-byte segment with a tag in the slot byte; 2+ segments are a run in the overflow pool of its band of `BAND_ROWS` rows (the ONE row partition). Only `RayCell::kind` decodes, only `store` encodes; compare grids by `rays_eq` / `rays()`.
- A vertex id is `stock_mesh::vertex_id` (never `as u32`); past `u32` = `overflow_mesh` (empty).
- `DexelGrid::from_bounds` has no cell cap: the preflight decides. A transient generation grid takes `GridCapRole::TransientGrid.capped_cell`.
- A `NotMeasurable` metric must abstain. Collision detection stays enabled.
- A summary field: `None` = not measured, `Some(0.0)` = zero.
- The air-cut threshold reads `air_cut_pct_of_total_runtime`, not cutting time; the air / low split is `SimulationCutSample::radial_engagement_class`.
- `average_engagement` is comparative only; a non-flat tool uses the engaged radius.
- In a cascade, `claims_reference` must be `machined_stock`. A new simulation stales no toolpath; regenerate the rest ops.
- Only a union writes a `MaterialSlot` (0 = stock); it never merges two. Every grid door refuses a slot `>= MATERIAL_SLOT_CAPACITY` (a storage tag). `DexelGrid::machined`: only `lower_conservative_top` sets it.
- `SimulationCutArtifact.trace`: shared `Arc`.
- `crosses_standing_material`: a stepped op is read against its realised step + one cell (`commanded_step_mm`), never its median bite.
- `rough_leaves_islands`: target = `adaptive3d::intended_floor_grid` (never a copy) eroded by the tool disc; no centre in reach = not compared; `cell > stock to leave` abstains.
- A cone table reads `max(sqrt(q)-r_tip,0)/t` exactly; only `radial_form` decides it.
- Rapid check: the high channel opens a candidate; the 16 samples in the tool disc decide (`wood_in_footprint`); known wood is a strike, no tolerance. Only `Unknown` has the slack. `Undecided` = an information line, no hit; only `own_cut_proves_clear` drops it.
- Rapids test the zones above the flutes; one no wider than the envelope is shadowed.

## Sentries (`cargo test -p rs_cam_core -q <args>`)

- `--lib -- storage_tests` (`dexel_storage_tests.rs`); `--test` material_per_segment_s1, added_material_cuts_as_stock_s6, measurability_abstention_r8, narration_denominator_and_hints_d7, air_cut_one_time_base_g_airdenom, engagement_denominator_m3, a_fresh_stock_pass_at_its_own_depth_is_not_an_overcut_g_overcutref, a_link_through_stock_is_flagged_g_linkplough (`link_cuts_stock`), a_rough_island_above_the_stock_to_leave_is_flagged_g_roughcov, thin_wood_that_stays_is_named_per_setup_row34.
- `--test` a_rapid_beside_a_wall_reads_the_samples_g_rapidrim, a_rapid_reads_known_wood_with_no_tolerance_g_rapidrim2, rapid_check_catches_real_side_strikes_g_rapid6497, rapid_check_catches_shallow_plunges_g_rapidplungetol, a_body_zone_meets_the_stock_p22_0c; `--features test-support --test one_contact_finding_on_every_surface_p22_0c`.

History: `planning/folder_notes/rs_cam_core__stock.md`.
