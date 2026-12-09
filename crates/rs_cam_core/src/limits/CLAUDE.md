# `limits/` — one limit name, one check record

The gates (after the simulation) and `feeds::planned` (before it) read the same `CutGroup`, `ByGroup` and `scope`.

## Files
- `mod.rs` — `LimitId`, the one list of limits, and the mappings from each old list (`of_limit_kind`, `of_criterion`, `of_binding`, `of_rpm_limit`, `of_axial_binding`). `LimitId::text` is the one writer of a limit name.
- `check.rs` — `Check`, `CheckState` (`Within`, `Exceeds`, `NoNumber(NoNumberReason)`, `NotApplicable(Geometry)`), `BoundSide`, `basis_of_bound`.
- `project.rs` — projections of the old records (`of_criterion`, `of_envelope`, `of_judged_value`, `of_rpm_choice`).
- `row.rs` — `CheckRow`, THE display row, built only in core (`rows_of_verdict` destructures `ToolpathLoadVerdict` in full); `Subject`, `Caveat`, `Tone::of` (THE tone rule), `margin_face`, `rank_cmp` / `worse_than` (THE rank). No `Check` holds a NaN or an infinity.
- `cut.rs` — `Cut`, `CutKind`, `EntryKind`, `CutEngagement`, `CutSource`, `CutFacts` (private; one constructor `CutFacts::declared`, called only in `compute/catalog/cuts.rs`), `BodySides`, `CutGroup` (`CutKind::group`, no wildcard), `ByGroup<T>` (one constructor `from_fn`).
- `sample.rs` — `Cut::of_sample` (`None` exactly when the sample removes nothing), `SampleContext`, `CapTable`. No allocation per sample (G-SIMMEM).
- `scope.rs` — `scope(LimitId, CutGroup)`: `Judged`, `NotJudged` or `NotACutLimit(PlanReason)`. One match, no wildcard, one table for both sides.
- `exemptions.rs` — `EXEMPTIONS`, the one list of exemptions. A scope read in product code carries an `EXEMPT` marker comment with its row ids. `resolution.rs` — THE "not calculated at this resolution" rule (`NotResolved::text`); text only, never an export gate.

## Invariants
1. No code here names an operation type, family or pass role, and the folder imports nothing from `compute/` or `session/`. The guard `tests/no_limit_reads_the_op_type_p29_last.rs` and the private types hold it. A new mechanism declares its fact in `cuts()` and judges every cut group, before and after the simulation.
2. Each mapping from an old list names every variant. A second argument that tells two limits apart is a typed value (`ChipSide`), never a bool.
3. `Geometry` is a closed list. An exemption is `Physical(Geometry)`, `NeedsRuling` or `Ruled`; no fourth class. A scope skip is `NoNumber(NoBound)` or `NoNumber(NotJudgedHere)`, never `NotApplicable`. ONE function, `scope_cell_state`, gives the state of a scope cell on both sides.
4. A projection takes the state of the old record and does not judge a second time; where the placement does not judge, read `SafeEnvelope::stated_value_check`.
5. `Basis::setting` and `Basis::gates_export` equal the methods of the `BoundSource` that `basis_of_bound` read.
- `ProjectSession::limit_rows` is the one door to the rows. A limit with no sample gate (`gate_of` gives none) is judged only by the envelope (row `S-NoSampleGate`).

## How to add a limit
1. Add a `LimitId` member. The compiler stops at three matches: `scope`, `feeds::planned::planned_limit_of`, `tool_load::groups::gate_of`.
2. Before the simulation: one `impl feeds::planned::PlannedLimit`, and one arm in each envelope match for a new `CeilingEdge` or `ValueCheck`. No limit decides a scope or walks the cut list.
3. After the simulation: one `tool_load::MetricEvaluator`, a `groups::Gate` variant, a field of `tool_load::verdict::GroupVerdicts`.

## Sentries
`cargo test -p rs_cam_core -q --test every_limit_is_a_limit_id_p29_2 --test the_exemption_list_only_shrinks_p29_3 --test a_sample_states_its_cut_kind_p29_3 --test every_limit_judges_every_declared_cut_p29_7 --test a_slot_reads_the_force_budget_under_every_op_p29_5 --test one_record_on_every_surface_p29_10 --test every_declared_cut_is_judged_at_the_stated_point_p29_10 --test no_limit_reads_the_op_type_p29_last`. A closed exemption row lowers the pin.

History and reasons: `planning/folder_notes/rs_cam_core__limits.md`.
