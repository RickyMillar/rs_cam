# Stage 6a-2: the envelope memo (G-ENVMEMO)

Base: `f1fd820aa` (`f7adbee0d` changes planning files only). Built, not committed.

## Status

- The session builds each safe envelope one time for each set of inputs. A question with the same inputs builds nothing.
- `verdict_findings` plus the walk is below the base time in each row of the table. The goal is met.
- 113 programs and the rivmap100 program are identical to those of 6a, byte for byte. The diagnostics files are equal.
- Two of the tests that I ran are red. Both are in `triage.md` (see "Tests").

## What I built

1. `session/envelope_memo.rs` holds `EnvelopeMemo`. It replaces `UnmodulatedRowMemo`.
2. `ProjectSession::safe_envelope_held(tc, modulation)` is the one door in the session to `SafeEnvelope::for_cut`.
   `safe_envelope`, `safe_envelope_unmodulated`, `LimitRows::envelope` and `stated_cut_over_a_limit` read it.
   The stated point and the measured placement get the envelope through these functions.
3. The key is `EnvelopeInput::memo_key()` (`feeds/envelope.rs`), the text of the value that `for_cut` receives.
   One function makes the key and calls `for_cut` with the same argument. The function names each field, with no `..`.
   The vendor table is one embedded table, so its address stands for it.
4. The memo holds at most two entries for each toolpath: one with no run modulation, one with the modulation of the stored result.
   Each read removes the entries of toolpaths that the session does not hold.
5. The lock is free while `for_cut` runs. Two threads that miss together each build the same envelope.
6. The memo holds a refused pairing (`Err`) with the same key.
7. A clone of the session starts with an empty memo.

## Calls and times

Project: rivmap100. Medians in ms. The load of the machine was 13 to 16, so a small difference is noise.
"Base" is the tree before 6a. The columns are `verdict_findings` + walk. The brackets hold the number of `for_cut` calls.

| Event | Base | 6a, sum of an earlier run | With the memo |
|---|---|---|---|
| held | 241.0 + 103.7 (12) | 348 (16) | 22.7 + 25.1 (0) |
| name edit | 236.2 + 105.5 (12) | 356 (16) | 21.5 + 23.9 (0) |
| feed edit, op 0 | 104.4 + 0.1 (4) | 92 (5) | 54.3 + under 0.3 (1) |
| feed edit, op 1 | 89.8 + 0.1 (4) | 131 (6) | 50.4 + 1.2 (1) |
| feed edit, op 2 | 87.0 + 0.4 (4) | 166 (7) | 3.3 + 1.4 (1) |
| feed edit, op 3 | 96.6 + 4.0 (4) | 166 (7) | 4.9 + 3.9 (1) |
| first question, empty memo | 240 + 227 (16) | not measured | 22.3 + 127.2 (4) |

- The walk ALONE is about 1 ms longer than the base walk for a feed edit of op 1 and op 2. The sum is less.
- In the held row, the project findings take about 18 ms of each of the two parts. Each part computes them one time.
- In the earlier run the base sums were 311, 296, 87, 103, 86 and 74 ms. Compare the 6a sums with those.
- The times come from a binary with timers. The final source has no timer.

`suggest_slots` runs before the key exists. It takes 0.010 to 0.016 ms for 8 calls (about 2 us each).
The key text takes 0.11 to 0.19 ms for 8 calls (about 20 us each).

## Memory

The numbers are the slope of the resident memory over batches of 200 clones.

| Toolpath id | One envelope |
|---|---|
| 1 (3D Rough) | about 267 KB |
| 7 (Face) | about 211 KB |
| 2 (Scallop) | about 68 KB |
| 3 (Project Curve) | about 41 KB |

A key is 3.0 to 3.4 KB. rivmap100 with 8 entries holds about 1.2 MB.
The largest toolpath holds about 0.55 MB, below the limit of 5 MB.

## Proof of equal results

The final CLI against the final CLI of 6a:

- 22 speed gate jobs and 91 board programs: 113 of 113 files are identical, the header lines included.
- rivmap100: the program is identical, and `summary.json` and the 4 diagnostics files are equal.
- 637 output files of the jobs: the JSON files differ only in `debug_trace` (times). The run books differ only in the build stamp.

## Sentry and injections

`tests/the_envelope_memo_reads_each_input_g_envmemo.rs`, 5 tests. It changes each input and compares the answer with that of a
clone that has an empty memo. It also counts the new envelopes. A new field of `EnvelopeInput` is a compile error in the test.
On this fixture the stock box, the padding, the Z flip and the dressups do not move the answer.
For these four only the count proves the key.

Each of the 17 injections is red. I restored each one.

| Injection | Red by |
|---|---|
| the key without: operation, tool, machine, material, spindle policy | "an old answer" and the count |
| the key without the whole context | the count for its 6 parts, "an old answer" for the model box and the earlier leave |
| the key without the modulation | `a_modulated_run_gives_a_new_envelope` |
| the key without the model box, without the earlier leave | "an old answer" and the count |
| the key without the stock box, the padding, the dressups, the Z flip | the count |
| no hold of an `Err` | `a_refused_pairing_is_held` |
| no removal of deleted toolpaths | `the_memo_holds_two_envelopes` |
| one slot for the two modulations | `a_question_with_the_same_inputs_builds_nothing` |
| a clone keeps the entries | "a clone starts empty" |

## Tests

- The new sentry: 5 passed.
- 26 core tests by name (the readers of the envelope, the session sentries): 25 files green, 1 file red.
  Red: `a_job_with_each_finding_exports_and_names_it_k6::a_ramp_that_rubs_..._k6` (2100 against 1342 mm/min).
  It was red with the same text before this stage (`triage.md`, cause `ab2d7d13d`).
- 6 viz tests by name: 5 files green, 1 file red.
  Red: `readiness_shows_the_limits_g_readylimits::readiness_paints_one_row_per_limit_g_readylimits` (`triage.md`, wrong expectation).
- 1 CLI test, `the_summary_prints_the_limit_rows_p29_10`: green.
- The workspace clippy command of the root `CLAUDE.md`: exit 0. `rustfmt --check` on each changed file: clean.
- NOT run: core `--lib`, viz `--lib` and the MCP tests, because of the limit "no full build of a test crate". Clippy compiles them.

The core tests: `a_row_softens_only_under_a_current_modulation_p30_2`, `one_record_on_every_surface_p29_10`,
`the_simulation_is_placed_not_fed_back_k7`, `each_warning_reaches_the_program_g_headerwarn`,
`a_finish_that_slots_through_left_stock_exceeds_g_finishdepth`, `a_job_with_each_finding_exports_and_names_it_k6`,
`the_envelope_states_its_deflection_abstention_t4`, `feed_modulation_has_three_modes_p32`,
`the_envelope_finding_reads_the_gate_feed_p20i`, `a_project_curve_ladder_holds_through_the_session_p33`,
`a_stated_cut_over_any_limit_warns_review_f4`, `a_plunge_chip_below_the_vendor_chip_is_advisory_chk2`,
`a_thin_chip_and_a_closed_groove_are_reported_chk2a3`, `a_planned_cut_and_its_samples_share_one_plane_p29_10`,
`the_rigidity_default_is_hobby_grade_p11c`, `feed_modulation_is_a_project_switch_p31`, `no_limit_reads_the_op_type_p29_last`,
`wanaka_suggest_integration`, `every_limit_judges_every_declared_cut_p29_7`, `a_slot_reads_the_force_budget_under_every_op_p29_5`,
`command_registry_completeness`, `mutation_paths_invalidate_alike_p0`, `one_heights_resolver_for_every_surface_p3_1`,
`one_run_state_for_every_surface_w1`, `stale_set_has_one_answer_wp28`, `unset_values_refuse_s11`.

The viz tests: `the_card_shows_one_planned_row_and_a_drawer_p29_10`, `readiness_shows_the_limits_g_readylimits`,
`one_verdict_on_every_surface_s1c`, `the_gui_reads_the_session_suggest_door_p29_9`,
`the_limit_rows_read_their_own_bound_g_ownbound`, `the_envelope_plot_shows_only_what_limits_the_cut_p5c`.

## Breaks

- `safe_envelope_with` and `UnmodulatedRowMemo` are deleted. Both were private to core.
- New public functions for tests: `envelope_builds()` and `envelopes_held()`.

## Open points

1. Four callers of `for_cut` do not go through the session door: `CutterOpProfile::for_combo` (`feeds/profile.rs`),
   the apply of a pick (`feeds/suggest/apply.rs`), `compute/geometry_default.rs` and `state/runtime.rs` of viz.
   The last one has its own memo (F216).
2. The project findings run two times after an edit, about 18 ms each.
3. `simulation_triage_with_report` is queue row 6a-3.
