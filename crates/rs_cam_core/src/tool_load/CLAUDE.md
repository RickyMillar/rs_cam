# `tool_load/` — the cutting-load guardrails

Independent gates over a simulated cut. Entry: `tool_load::evaluate_toolpath`.

## Files
- `mod.rs` — the monitor, the report entry point, `resolution_by_group`. `context.rs` — `ToolpathLoadContext` (private fields, one constructor `of_operation`; lends `sample_context()`).
- Gates: `chipload.rs`, `power.rs`, `deflection.rs`, `depth.rs`, `plunge_stress.rs`, `drill_gates.rs` (chip welding, peck, plunge feed); `rubbing.rs` (`RubbingGate`, `GrooveReading`; report-only); `vendor_depth.rs` (`VendorDepthGate`: only a cut with no force-budget depth).
- `cut_force.rs` — the report-only force reading; `force_field.rs` — `ForceField`, `ForcePlane`; `load_fraction.rs` — the one load `L`.
- `groups.rs` — `populations`, `MetricEvaluator`, `judge_by_group` (THE driver), `Gate`, `gate_of` (no wildcard), `judged_only_before_the_simulation`, `stated_row_warns_at_export`.
- `locality.rs` (`judged_group`), `boundary.rs`, `verdict.rs` (`GroupVerdicts`, `ChipBoundsSource::of_row`), `display.rs`, `distribution.rs` (`MetricText`, the one writer of a chart title), `metric_guide.rs`.

## Invariants
- Every gate judges every removing sample of its group (`locality::judged_group`) through `groups::judge_by_group`; a group that `Exceeds` joins `criteria()`. No gate walks the trace for its population or reads the op kind (`no_limit_reads_the_op_type_p29_last`: zero tolerance here). A new gate judges every group through `judge_by_group`, or it does not compile.
- The chipload gate reads the PEAK chip, `display::peak_chip_per_tooth`, against the printed band at every depth (no de-rate). `chipload::has_chip_number` is the validity test. Open gap: the heat map still paints the advance.
- The cutting load `L` is `load_fraction::chip_load_fraction` only. Never write a second form.
- `sample_power_kw`, `sample_tip_deflection_mm`, `cut_force::sample_peak_force_n` and `display::peak_chip_per_tooth` call `feeds::cut_load::CutLoad`; never call a model function here. One engagement, `Engagement::from_sample` at `axial_engagement_mm`; no gate reads `axial_doc_mm`.
- A gate with no population proved nothing; check the count. A sample's material is `effective_material_for_sample`; split populations ONLY in `evaluate_toolpath`.
- Power and deflection read `Material::force_line()`. A force-line or grain-factor change needs the slow `--test` sims, not `--lib`.
- F197: a stale trace rewrites a verdict only through `ToolpathLoadVerdict::mark_simulation_stale`. F070: build a gate context with `ProjectSession::load_context_parts(..).ctx()`; a test calls `ToolpathLoadContext::of_operation` with a real op and `CapTable::empty()`.
- The depth gate and the force reading read their group's facts (`ctx.group_facts(group)`). The deflection `Exceeds` limit is `deflection::exceeds_limit` (the envelope reads the same value; the modulator keeps 200 um); the compliance is `deflection::tip_compliance_mm_per_n`.
- The drill gates model the R-plane-rooted emitted schedule and read cutting geometry, not fed distance; a tapered drill uses the envelope diameter.
- Never read a depth row value as the deepest cut: `verdict::DeepestSample`. Only a sourced bound may refuse an export; a depth exceeds, never refuses.

## Sentries
`cargo test -p rs_cam_core -q --test <name>`: `no_removing_sample_is_outside_the_gates_p29_6`, `gate_population_vacuity_xvac`, `chipload_boundary_g_chip_ulp`, `the_depth_that_cut_is_a_measured_load_g_s3depth`, `the_cut_force_is_the_deflection_force_p17`, `the_gate_reads_the_printed_band_at_every_depth_p11b2`, `a_finish_that_slots_through_left_stock_exceeds_g_finishdepth`; `--lib tool_load::load_fraction`, `--lib _p42`. Full list: history file.

History and reasons: `planning/folder_notes/rs_cam_core__tool_load.md`.
