# `dressup/` — post-generation transforms

`apply_dressups` in `compute/execute/dressup_apply.rs` drives the passes from a `DressupContext`; `DRESSUP_PIPELINE` there lists every `DressupStep` in run order. Only these run outside it: `feedopt` (`session/compute/feed_opt.rs`), `apply_tabs` (`ProfilePass::emit_level` in `compute/execute/clearing_2d.rs`), `optimize_entry_descents_annotated` and `adaptive_feed_modulate_with_materials` (`session/compute.rs`), the 3D Rough emitters `emit_helix` and `emit_ramp`, and the clip re-entry step `apply_entry_at` (`session/compute/clip_entry.rs`). Add no other pass outside it.

## Files
- `mod.rs` facade; `entry_descent.rs` ramp and helix emitters; `entry_audit.rs`; `lead_side.rs` lead arc side (SAFETY: away from the `RingMaterial`; no side and no probe: no lead).
- `link.rs` link against retract; `arcfit.rs` lines to arcs within the 3D tolerance; `feedopt.rs`, `feed_modulation.rs`, `air_cut.rs`, `tsp.rs`; `tabs.rs` (`plan_profile_tabs` is THE placement, `resolve_hand_tabs` the one hand-tab resolver); `condition.rs` segment merge (off where `planner_applies_segment_merge`).

## Invariants
- SAFETY (G-BOARDRAPID): below the stock bottom a rapid enters only the op's own cut: `TriDexelStock::rapid_limit_z`.
- The retract COUNT is the lever: `filter_air_cuts` bridges an air run only when `machine::kinematics::retract_saves_time` says so; clearance `AIR_CUT_CLEARANCE_MM`.
- Every linking arm calls `relink_fragments` (`finish/surface_link.rs`), no second one; `OwnStockReplay` is the ONE replay of an op's own moves; `entry_split_z` the one split height.
- `ModulationContext::cutting_ceiling` is made only by `MachineProfile::cutting_ceiling`; the op `feed_max_rate` only lowers it. The folder denies lossy casts; user-length counts use `util::steps`.
- No emitter holds an entry number or its own formula: angle, radius, pitch and fallback come from `feeds::entry_rule::ResolvedEntry`. A non-centre-cutting tool (`EntrySafety::core`) clamps to the core rules.
- SAFETY: `entry_descent::hold_entry_chords` is the ONE owner of the lifted entry profile; every door that ships entry points (or lead points, `hold_lead_chords`) over a surface probe calls it.
- A reader of `MoveIntent::EntryPlunge` names `EntryApproach` in the same arm.
- The band holds the PEAK chip: `ModulationContext::radial_thinning`; `BandMid` and `feedopt` read the same lift. `feedopt` writes max(op feed, `UnliftedFeed` x lift) after the clips and the depth steps.
- The modulator builds one `feeds::engagement::Engagement` per move; its caps are the MINIMUM over the move's samples at `axial_engagement_mm`. `Move::feed_cap` binds last in every feed stage and only lowers; arc fit and segment merge join only moves with equal caps.
- `RunModulation` is built only by `ProjectSession::run_modulation_of`; `capped_limits` is THE list of limits whose row bound the modulator holds (`--lib the_declared_list_is_what_the_modulator_caps_p29_10`).
- `ModulationContext::mode` has no default; the input feeds are the DRESSED feeds. A load cap stops at the rubbing floor; a held move is counted.
- `tsp.rs`: rapid travel never grows; a reordered group's fed first move is never fed from elsewhere; a drill hole is ONE segment. The descent pass splits no entry retract (G-PECKSPLIT).

## Sentries
- `cargo test -p rs_cam_core -q --features test-support --test capability_link_moves_safety --test dressup_span_invariants --test constrained_max_modulation_f039 --test entry_moves_stock_aware_g_rampterrain`
- `... --test one_entry_rule_two_emitters_p29_8 --test a_feed_cap_binds_every_feed_stage_c38 --test feed_modulation_has_three_modes_p32 --test an_air_lead_is_an_approach_not_a_plunge_k4 --test a_lift_reads_the_wood_along_the_move_g_feedpath --test a_feed_is_written_after_the_last_moved_move_g_feedclip --test no_rapid_ends_below_the_stock_bottom_g_boardrapid`; `--lib _p40`, `--lib _p48`.

History, reasons, all sentries: `planning/folder_notes/rs_cam_core__dressup.md`.
