# `feeds/` — feeds and speeds

RPM, feed, plunge, ramp, depth and width for one cut, with sources. Entry: `feeds::suggest`.

## Files
- `mod.rs`; `input.rs` `FeedsInput` (private; `of_operation`); `row_key.rs` `RowKey` (private; only a vendor module opens it).
- `calculator.rs` `calculate_with`: `calculator/{speed,chip,cut,feed,power,close}.rs`, `calculator/spindle.rs` (`step5c_constant_chip`, the one RPM-choice door).
- `suggest.rs` + `suggest/{apply,invariants,axial_envelope,adaptive_entry}.rs`. A viz or CLI door never calls `SuggestContext::no_project` (viz scan `no_project_is_not_a_product_door_p29_9`).
- `sourced.rs`, `envelope.rs` (`SafeEnvelope`), `force_budget.rs`, `planned.rs` (THE pre-sim driver: `DeclaredCuts`, `PlannedLimit`, `judge_declared_cuts`, `BodyDepth`), `plane.rs`.
- `section.rs`, `engagement.rs` (`Engagement`, `EngagedDiameter`), `cut_load.rs` (`CutLoad`), `operating_point.rs`, `force.rs`, `geometry.rs` (`RadialThinning`, `UnliftedFeed`), `geometry_class.rs`, `cutter_constraints.rs` (`vendor_ap_ceiling_mm`: THE row depth ceiling, at the key diameter), `predict.rs`, `efficiency.rs`.
- `vendor_lut.rs`, `vendor_lookup.rs`, `vendor_normalize.rs`, `series.rs`; `extrapolation.rs` + `extrapolation/{size,hardness,family,drill,plunge}.rs`; `ramp.rs`, `entry_rule.rs`, `plunge.rs`, `vertical.rs`.
- `profile.rs`, `quantities.rs`, `provenance.rs`, `support.rs`, `lock.rs`, `rationale.rs`, `feed_explanation.rs`, `explain_payload.rs`.

## Invariants
- Chip first: Step 5 feeds the PEAK chip at the band chip; lift width: `CutList::full_feed_width`. `RadialThinning` is the one thinning rule.
- The printed band holds at every depth: no reader de-rates by depth. A V-bit row is read at its printed key, a tapered row at its tip.
- A STATED depth ships with its own speeds; only a default depth is lowered. Suggest writes geometry only on an `EnvelopePick`, never a raise. An envelope edge reads the plane, never the stated cut.
- `apply` is THE write (F114); every apply door calls `accept_unsourced`. No limit or metric file here reads the op type, family, role or depth rule (`no_limit_reads_the_op_type_p29_last`). A new fact is declared in `compute/catalog/cuts.rs`.
- Every forward load read calls `CutLoad` through one `Engagement`; only an inverse (`fz_cap_for_peak_force`, `feed_for_kw`, `depth_at_budget`) calls a model function. A sample reads `OperatingPoint::of_sample` and `axial_engagement_mm`. Suggest reads no simulation.
- `FeedsResult::power_kw` `None` = not modelled, never 0.0. One force line, `Material::force_line()`.
- Plunge and ramp read the feed before the lift (`UnliftedFeed`); every vertical feed goes through `VerticalRateLimit`. Both entry emitters read `ResolvedEntry`. Suggest writes no entry style.
- The rubbing floor warns, never lifts. `DEFLECTION_BACKOFF_TARGET_UM` is the one 200 um.
- Each depth limit judges every declared cut; an edge is the lowest `Always` cut; a `MayOccur` cut or an entry is a check, never a ceiling.
- S11: no raw fallback; `Unbacked` gives no feeds. `constant_chip_gap` is the one RPM refusal. F201: the Unsourced count of `formula_constants()` is pinned.

## Sentries
`cargo test -p rs_cam_core -q --test <name>`: `one_cut_gives_one_load_on_every_door_p29_1`, `every_limit_judges_every_declared_cut_p29_7`, `one_d_eng_door_for_every_engagement_p15`, `one_sample_depth_for_every_door_m4`, `one_vertical_rate_limit_for_plunge_drill_and_ramp_p20b`, `one_entry_rule_two_emitters_p29_8`, `every_feeds_formula_constant_states_its_source_f201`, `lookup_parity`. More: history file. Golden `feeds_matrix_instrument_fm1` (`--features heavy-tests`).

## Traps
- In one commit: a feeds change re-blesses FM1 (`RS_CAM_UPDATE_FEEDS_MATRIX=1`) and names the moved cells; a new Unsourced constant gets an F201 row and a new pin.
- `wanaka_suggest_integration` is slow: ask first. `the_envelope_meets_its_time_budget` fails under load; run it alone.

History and reasons: `planning/folder_notes/rs_cam_core__feeds.md`.
