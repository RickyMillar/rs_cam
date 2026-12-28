# `dressup/` — post-generation transforms

`apply_dressups` in `compute/execute/dressup_apply.rs` drives the passes; `DRESSUP_PIPELINE` there lists every `DressupStep` in run order. Only these run outside it (add no other): `slot_rows` and `feedopt` (`session/compute/{slot_rows,feed_opt}.rs`), `apply_tabs` (`ProfilePass::emit_level` in `compute/execute/clearing_2d.rs`), `optimize_entry_descents_annotated` and `adaptive_feed_modulate_with_materials` (`session/compute.rs`), the 3D Rough emitters `emit_helix` and `emit_ramp`, and the clip re-entry `apply_entry_at` (`session/compute/clip_entry.rs`).

## Files
- `entry_descent.rs` ramp and helix emitters; `entry_audit.rs`; `lead_side.rs` lead arc side (SAFETY: away from the `RingMaterial`; no side, no probe: no lead).
- `link.rs` link or retract; `arcfit.rs` lines to arcs in the 3D tolerance; `slot_rows.rs` raster slot parts (only lowers feeds); `feedopt.rs`, `feed_modulation.rs`, `air_cut.rs`, `tsp.rs`; `tabs.rs` (`plan_profile_tabs` places, `resolve_hand_tabs` resolves hand tabs); `condition.rs` segment merge (off where `planner_applies_segment_merge`).

## Invariants
- SAFETY (G-BOARDRAPID): below the stock bottom a rapid enters only the op's own cut: `TriDexelStock::rapid_limit_z`.
- `filter_air_cuts` bridges an air run only when `machine::kinematics::retract_saves_time` says so.
- Each linking arm calls `relink_fragments` (`finish/surface_link.rs`); `OwnStockReplay` is the ONE replay of an op's own moves.
- `ModulationContext::cutting_ceiling` is made only by `MachineProfile::cutting_ceiling`; the op `feed_max_rate` only lowers it. The folder denies lossy casts; counts use `util::steps`.
- No emitter holds an entry number or formula: `feeds::entry_rule::ResolvedEntry` gives them. A tool with a core (`EntrySafety::core`) clamps to its rules; it ramps only along a cut as wide as the core, else it plunges and warns.
- SAFETY: `entry_descent::hold_entry_chords` is the ONE lift of the entry profile; each door with entry or lead points over a probe calls it.
- A reader of `EntryPlunge` names `EntryApproach` in the same arm.
- SAFETY (rows 55, 58, 59): `EntryDescentLaw` feeds entries, leads and the Bore helix; `feed_cap` holds a steep move.
- The band holds the PEAK chip: `ModulationContext::radial_thinning`; `BandMid` and `feedopt` read the same lift. `feedopt` writes max(op feed, `UnliftedFeed` x lift) after the clips and the depth steps.
- The modulator builds one `feeds::engagement::Engagement` per move; its caps are the MINIMUM over the move's samples at `axial_engagement_mm`. `Move::feed_cap` binds last in every feed stage; arc fit and segment merge join only moves with equal caps.
- `RunModulation` is built only by `ProjectSession::run_modulation_of`; `capped_limits` is THE list of limits whose row bound the modulator holds (`--lib the_declared_list_is_what_the_modulator_caps_p29_10`).
- `ModulationContext::mode` has no default; the input feeds are the DRESSED feeds. A load cap stops at the rubbing floor; a held move is counted.
- `tsp.rs`: rapid travel never grows; a reordered group's fed first move is never fed from elsewhere; a drill hole is ONE segment. The descent pass splits no entry retract (G-PECKSPLIT).

## Sentries
- `cargo test -p rs_cam_core -q --features test-support --test capability_link_moves_safety --test dressup_span_invariants --test entry_moves_stock_aware_g_rampterrain`
- `... --test a_core_tool_goes_down_only_beside_its_core_g_coredescent --test a_feed_cap_binds_every_feed_stage_c38 --test a_raster_feeds_its_slot_line_unlifted_g_zigzagslot --test the_board_is_wood_for_the_feed_g_boardfeed --test a_lift_reads_the_wood_along_the_move_g_feedpath --test a_feed_is_written_after_the_last_moved_move_g_feedclip --test no_rapid_ends_below_the_stock_bottom_g_boardrapid --test an_entry_holds_its_vertical_rate_row55 --test a_bore_and_a_lead_hold_their_z_rate_row59`; `--lib _p40`, `_p48`, `row16h`, `row55`.

History: `planning/folder_notes/rs_cam_core__dressup.md`.
