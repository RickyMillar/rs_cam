# `tool/` — cutter geometry

One module per cutter family; the trait lives in `mod.rs`.

## Files

- `mod.rs`: the cutter trait, `cusp_radius`, `cusp_radius_mm`, `valley_radius_mm`, `edge_drop_by_profile`, `helix_lag_rad` (one helix lag for every reader), `DEFAULT_HELIX_DEG` (the helix of a cutter that states none).
- `flat.rs` (`FlatEndmill`), `ball.rs` (`BallEndmill`), `bullnose.rs` (`BullNoseEndmill`), `tapered_ball.rs` (`TaperedBallEndmill`), `vbit.rs` (`VBitEndmill`).
- `size_units.rs`: `SizeUnits` (mm or inch), inch fractions, the length parser; display only (lengths stay mm).
- `body.rs`: `ToolBody`, the axial zones (`zones()` is THE table; one `pub(crate)` constructor, called by `ToolDefinition`); `MountedBody` = body + head bands (`ToolDefinition::mounted`, THE constructor; `first_above_flutes()`, `head_zone`; `ZoneKind` names a collision part). `CoreZone` (`ToolBody::core`) owns every core rule (plunge, line, zigzag, helix, `clamp_descents` / `max_ring_slope`); `cut_table`, `envelope_table`, `core_of` (`MillingCutter::tool_body`).
- `domain.rs`: `ToolDimension::domain` (math bounds), `ui_range` (GUI drag only), `ToolGeometryError`. A shank is `> 0` (a stated 0 refuses; unknown is `Unknown`); its drag starts at `ToolDomain::lowest_on_grid(SHANK_DRAG_STEP_MM)`.

## Invariants

- The cusp radius is what the tool FORMS; the valley radius is what it FITS INTO. They coincide on a taper and diverge on a bull nose.
- The holder and shank envelope is part of the tool, not the op; collision reads it.
- The body core (`ToolBody::core`, `tool::body::core_of`) gives the tool's limits; only `ToolDefinition` holds a body (`with_non_centre_cutting`). Only `CoreZone::from_geometry` halves the core diameter. Only a `CentreCutting::No(..)` fact gives a core (`ToolConfig::non_centre_cutting_geometry`); an `Unknown` tool keeps centre-cutting motion. Every reader asks the tool; nothing copies the limits.
- `clamp_descents` reads the fed chain through a `FedLead` (kept by `resume_at` and `CoreZone::follow`), never a bare anchor point.
- `upper_diameter_mm` is THE rule "the shank, else the envelope" (search guard `shank_diameter_planning_mm() > 0.0`). `max_cut_diameter_mm` is the cutting cap; every tapered-ball feeds door clamps at it (`feeds::CutBody`, `EngagedDiameter::of_tool`).
- A V-bit's programmed Z is its flat tip face; the tip is a `VBitEndmill::new` argument (`v_tip_planning_mm`). The 3 `vbit.rs` owners are the only V shape formulas (scan `one_vbit_shape_owner_g_vflattip`). An Unknown tip stops generation (`compute::not_set::tool_facts_not_set`).
- `profile_floor` (required): a proven floor of `h(rho)`: `Line` (tapered ball), `Zero` (flat; plus `CellCut`); `Off` evaluates (`DropEnvelope::can_raise`).
- An edge drop is the highest point of `z - height(rho)` over the edge (`mod.rs::edge_drop_by_profile`); a `facet_drop` reports `found` only for a tangency, or `drop_cutter` skips the edges.
- A cutter constructor returns `Result`, never asserts; every tool door calls `ToolConfig::validate`; `ui_range` refuses nothing. A stick-out shorter than the flute is valid; `tool.stickout_shorter_than_flute` warns.
- A person reads a tool size through `ToolConfig::size_label` (`compute/tool_config.rs`): `Ø` = diameter, `R` = radius, in `effective_size_units`. G-code comment bytes stay as they are.

## Sentries

- `cargo test -p rs_cam_core -q --test <name>`: tool_scale_semantics_pr2, bull_nose_cusp_radius_g_bullcusp, tapered_cusp_radius_sentry, a_tool_outside_its_domain_is_refused_at_every_door_f029, tool_geometry_hygiene, edge_drop_matches_the_sampled_profile_g_tierburial, one_body_for_every_reader_p22_0c, a_turning_descent_holds_the_core_dwell_rule_p22_0c, the_drop_floor_changes_no_bit_g_dropfloor.
- `cargo test -p rs_cam_viz -q --test a_tool_size_reads_diameter_and_radius_g_toolsize`

## Do not

- Do not use the cusp radius as a reach answer. The reach map is in `maps/`.

History and reasons: `planning/folder_notes/rs_cam_core__tool.md`.
