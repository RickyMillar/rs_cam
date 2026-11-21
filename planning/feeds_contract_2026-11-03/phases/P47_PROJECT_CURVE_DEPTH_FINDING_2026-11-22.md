# P47: the Project Curve depth finding reads the sign rule of the op (2026-11-22)

Status: on the working tree, not committed. HEAD is `e9ae77cb7`. The message and the paths
for the commit are in `p47/COMMIT_MSG.txt`. Operator ruling 2026-11-22: "let's fix the
warning". Lead ruling: choice (a) of P46 decision D-1.

## 0. What failed and what is not verified

RESULT: no bar failed. Read these points first.

- The finding is NOT gone on ids 11 and 28 of the Wanaka proposal. The sign rule gives
  -4.0 mm for each (from above, stored depth -4.0): the tip is 4 mm above the surface model.
  By ruling 1 the finding fires. It has the new text and no auto-fix. It is gone on id 15
  (rule value +2.417820455 mm). Section 3.
- The row "from below, setup not flipped, positive depth" (section 4, decision D-1). The
  rule gives a negative lower bound there, so the finding fires. On a sheet the tip is in
  the air. On a model thicker than the depth the tool comes from the top through the model
  to `depth` above the bottom surface. That is a cut into the model, not a trace in air.
  The text states both cases. I changed no motion (ruling 5). No job in the repository has
  this row; I did not measure such a cut.
- The GUI was not looked at. No screenshot shows the warning without its Fix button. The
  evidence is the code path (`issues.rs` gives a Fix button only to a diagnostic with
  `DiagnosticFix::ApplyStaleDefault`) and the core test on `Diagnostic::fix`.
- The GUI panel caller has no test that goes red when it passes a wrong setup. The type
  forces a context, and the call is `session.setup_context_of_toolpath(tc.id)`. The two
  session doors have such a test (section 5).
- The MCP project summary was not called. It calls the same `validate_stale_defaults`.
- Two reds in the gates are reds of HEAD (section 6): the golden (exactly the 46 known
  rows) and `a_straight_plunge_entry_is_exempt_only_leaving_its_hole` of
  `a_clearing_cut_holds_the_pass_load_g_adaptpassload` (the same two moves, 2810 and 6159,
  in the lead's HEAD log `final/gate_more.log`).

Deviations from the brief (each is a decision for the lead, section 7):

- The rule and its ids have new names (no legacy): a negative depth is not the condition
  now. D-2.
- `StaleDefault::new_value` is `Option<f64>`; the wire of `default_findings` has
  `"new_value": null` for this rule. D-3.
- I corrected comments that P29-9 9b made false (three files, section 2). No assertion
  changed.

## 1. The change

One rule, one place. `compute::validate::check_project_curve_tip` calls
`ops::project_curve::tip_depth_into_material_mm(depth, direction, flipped)`, the function
that the kernel emits its Z by (`project_curve.rs`, "the one sign rule of the depth"). No
second copy of the sign logic exists. The finding fires only when the value is under 0. A
value of 0 (the tip on the surface) gives no finding, as before.

The frame. `validate_one_toolpath` has a sixth input, `setup: &SetupEvalContext`. That type
is the setup context that generation builds (`SetupEvalContext::build_for_setup`); its
`local_to_global` is the `setup_transform` of the op. The new reader
`SetupEvalContext::z_flipped` reads the flip as `ExecutionContext::z_flipped` does, by the
one rule `SetupTransformInfo::is_z_flipped`. The input is not a `bool` and not an `Option`:
a caller cannot leave it out and cannot type `false`. The new session door
`ProjectSession::setup_context_of_toolpath(id)` builds it with the setup lookup of
generation. A toolpath that no setup holds reads the identity setup, as in generation.

The callers, each with the real setup:

| Caller | File |
|---|---|
| `validate_stale_defaults` (CLI `summary.json`, MCP project summary) | `compute/validate.rs` |
| `diagnose_toolpath_at_depth` (session) | `session/compute/toolpath_diagnostics.rs` |
| the toolpath properties panel | `rs_cam_viz/src/ui/properties/mod.rs` |
| the test `ribbon_and_mcp_diagnostic_ids_n4` | `rs_cam_viz/tests/` |

The auto-fix is deleted. The finding states `new_value: None`. The adapter
(`from_stale_default.rs`) gives a `DiagnosticFix` only to a finding with a new value, so the
diagnostic has `fix: None` and the GUI shows no Fix button. `apply_stale_default_to_op`
returns before its `match` when the finding has no new value. The finding stays a warning
(`warn(Danger::Part)`); no job is refused.

Names (BREAK): `StaleDefaultRule::ProjectCurveNegativeDepth` is
`ProjectCurveTipAboveSurface`; the rule id `project_curve_negative_depth` is
`project_curve_tip_above_surface`; the diagnostic id `stale.project_curve_negative_depth`
is `stale.project_curve_tip_above_surface`. The panel face is "The tip is above the surface
model".

## 2. Other text

- `session/compute/diagnostics.rs`, the hint of the `GeneratedEmpty` verdict: it named the
  old check and "its fix flips the sign". It now says that the sign depends on the direction
  and the setup, and that a warning states the tip position.
- `tests/project_curve_depth_sign.rs`: the header and two comments said that "from below,
  depth -2" is in the air and named the auto-fix. By the sign rule that case is 2 mm into
  the material from the top. Comments and one assertion message only.
- `compute/execute/curve_engrave.rs` and `project_curve_chaining.rs`: a comment said "the
  session never reaches" the from-below arm on a setup that is not flipped. Id 15 of the
  Wanaka proposal reaches it. Comments only.
- `FEATURE_CATALOG.md`, the Project Curve row: one paragraph on the warning.

## 3. The Wanaka proposal

Frames read from `planning/rivmap_block_job/nz_wanaka_21_lead_proposal.toml`: all three
toolpaths are in setup "1 Back", `face_up = "top"` (not flipped), surface model id 4.

| Id | Direction | Stored depth | Rule value (mm into the material) | Finding at HEAD | Finding now |
|---|---|---|---|---|---|
| 11 "River channel 6 mm, pass 7 of 7" | from above | -4.0 | -4.0 | yes, with a sign-flip fix (+4.0) | yes, new text, no fix |
| 28 "Lake outline channel 6 mm" | from above | -4.0 | -4.0 | yes, with a sign-flip fix (+4.0) | yes, new text, no fix |
| 15 "V rivers and lakes" | from below | -2.417820455 | +2.417820455 | yes (false), fix +2.417820455 | none |

Text before (id 11, HEAD): "Project Curve depth is negative: it cuts air. The Project Curve
depth is -4.000 mm, a negative value. A positive depth goes into the material. With the
direction From Above, a negative depth lifts the tool into the air for the whole toolpath,
so it cuts nothing. Set the depth to +4.000 mm for a 4.0 mm deep cut."

Text now (id 11): "Project Curve tip is above the surface. The tip is 4.000 mm above the
surface model. The depth into the material is -4.000 mm (stored depth -4.000 mm, direction
From Above, the setup is not flipped). The tip does not go into the surface. The tool cuts
only the material that stands higher than the tip."

The full records of both builds are in `p47/finding_text.txt`.

## 4. The rows of the rule

| Direction | Setup | Fires when | Text says the tip is above |
|---|---|---|---|
| from above | not flipped | depth under 0 | the surface model |
| from above | flipped | depth under 0 | the surface model |
| from below | flipped | depth under 0 | the surface model |
| from below | not flipped | depth over 0 | the bottom surface of the surface model |

Text of the fourth row (depth +2): "The tip is 2.000 mm above the bottom surface of the
surface model. The depth into the material is -2.000 mm or more (stored depth 2.000 mm,
direction From Below, the setup is not flipped). In a setup that is not flipped the tool
comes from the top. Where the model is thinner than 2.000 mm, the tip is in the air above
the model. Where the model is thicker, the tip is in the model."

The rule gives a lower bound on that row (exact on a sheet; `project_curve.rs` doc). The
text does not claim "air" there.

## 5. Tests and red proofs

Lib tests of `compute::validate` (each row runs in a session with a real setup; the flipped
rows use a `FaceUp::Bottom` setup, and each row also reads `ProjectSession::diagnose_toolpath`):

- `the_tip_finding_fires_in_each_frame_where_the_rule_puts_the_tip_in_air_p47` (four rows)
- `the_tip_finding_is_silent_in_each_frame_where_the_rule_says_the_tip_cuts_p47` (four rows)
- `a_negative_stored_depth_that_cuts_has_no_finding_p47` (the values of id 15)
- `the_tip_finding_is_silent_on_zero_depth_in_each_frame_p47`
- `the_tip_finding_carries_no_auto_fix_p47` (no new value, no `fix` from the adapter and
  from the session door, the fix door writes nothing)

Lib tests of `diagnostics`: `stale_default_adapter_gives_no_fix_to_a_finding_with_no_new_value_p47`;
`stale_default_adapter_carries_fix` now uses the plunge rule as its sample.

Red proofs (`p47/red.sh`, `p47/revert.py`, output `p47/red_proofs.txt`). Each hunk was
reverted alone, the tree compiled, and the tree was restored (the diff after the six proofs
is equal to the diff before them).

| Hunk reverted | Red tests |
|---|---|
| `rule`: the condition reads the stored sign only | 4 (fires, silent, negative-that-cuts, no-fix) |
| `frame`: the setup context reports no flip | 3 |
| `project_door`: `validate_stale_defaults` passes the identity setup | 3 |
| `toolpath_door`: the session door of one toolpath passes the identity setup | 3 |
| `no_fix`: the finding states the sign flip as its new value | 1 |
| `adapter`: the adapter gives a fix to a finding with no new value | 2 |

The GUI panel caller is not in this table (section 0).

## 6. Bars and gates

Release CLI of this tree (scratch `p47/cli_p47`; the hash of `git diff -- crates` is the
same at the build, at the runs and at the gates).

| Bar | Result |
|---|---|
| rivmap100 (`planning/fixtures/rivmap100/rivmap100_live_0925.toml`, read in place) against `p44b/riv_head.nc` | HELD: the same bytes |
| Wanaka proposal, setup "1 Back" against `final/1Back.nc` | HELD: the same bytes |
| Wanaka proposal, setup "3 Front" against `final/3Front.nc` | HELD: the same bytes |
| Collisions, rapid collisions, failed checks | 0, 0, 0 on each run |
| The finding on ids 11, 28, 15 | 11 and 28 fire by the rule (new text, no fix); 15 is gone |
| `target/release/rs_cam_gui` | not built again (file time 06:35, before the first edit) |

Gates (`p47/gates_p47.sh`, tag `p47`, after the last code edit; outputs `p47/gates.txt`,
`p47/gates_viz.txt`):

| Gate | Result |
|---|---|
| `test -p rs_cam_core -q --lib` | 2 873 pass, 1 red: `feeds::envelope::tests::the_envelope_meets_its_time_budget` (known) |
| `p47` group (8 core binaries: `project_curve_depth_sign`, the two W6.5 Project Curve sentries, `diagnostics_json_keys_ses01`, `feed_optimization_refusals_wp18`, `one_steady_feed_for_the_cap_the_gates_and_the_card_p20e`, `a_project_curve_ladder_holds_through_the_session_p33`, `generated_empty_refusal_g_entryempty`) | 28 pass, 0 red |
| `other` sentries (20 binaries) | 141 pass, 0 red |
| op golden | red on exactly the 46 rows of `opgolden_known_46_rows.txt` (sorted diff empty). Not blessed |
| `test -p rs_cam_cli -q` | 113 pass, 0 red |
| `test -p rs_cam_mcp -q` | 39 pass, 0 red |
| `more` sentries (`--features test-support,heavy-tests,research`, 19 binaries) | 18 binaries pass; 1 red, a red of HEAD: `a_straight_plunge_entry_is_exempt_only_leaving_its_hole` (moves 2810 and 6159, as in `final/gate_more.log`) |
| full clippy (the command of the root `CLAUDE.md`) | clean, exit 0 |
| `cargo fmt -p rs_cam_core -p rs_cam_viz -- --check` | clean, exit 0 |
| viz `--lib -- --test-threads 2` | 705 pass, 0 red (no `rs_cam_gui` process) |
| viz test binaries that name the touched files (19) | 19 binaries, 145 pass, 0 red |

## 7. Decisions for the lead

- D-1. The row "from below, setup not flipped, positive depth". The op puts the tip `depth`
  above the bottom surface and the machine comes from the top. On a thick model that is a
  cut through the model. The warning fires and says so. Choices: (a) keep; (b) a stronger
  finding for this row (the model-gouge guard may name it after generation already; not
  checked); (c) the op refuses the row. No motion changed in this phase.
- D-2. The new names (`project_curve_tip_above_surface`,
  `stale.project_curve_tip_above_surface`). A saved artifact or an agent prompt that reads
  the old id finds nothing.
- D-3. The rule stays in the stale-default library and in `default_findings`, with
  `new_value: null`. It is not a stale default. A move to the static checks of
  `diagnostics` is a larger change; not done.
- D-4. Ids 11 and 28 keep a warning by design of ruling 1. If the lead wants no warning on a
  cut of the stock above the surface, the rule needs the stock (a static rule cannot know
  it; the simulation findings state the air share after generation).
- D-5. `ProjectSession::setup_context_of_toolpath` gives the identity setup (not flipped)
  for a toolpath that no setup holds. Generation does the same
  (`SetupEvalContext::build_for_setup(session, None)`), so the check and the op agree. It
  is a default inside the session door, not at a caller. Ruling 4 names the callers; the
  lead decides if this door must return an error for such a toolpath.
- D-6. The old ids stay in planning text that this phase did not edit:
  `planning/rivmap_block_job.md`, `planning/feeds_contract_2026-11-03/NEXT_SESSION.md`,
  `phases/P2.md`, `P24_6mm_dialin.md`, `P24_compare.md`, the P46 note and message,
  `planning/ui_text_audit_2026-10-02/AUDIT.md`, `planning/design_audit_2026-09-17/core-compute.md`
  and two summaries of `planning/memory_budget_2026-10-01/w2/`. No file under `crates/`,
  `.claude/` or `FEATURE_CATALOG.md` names an old id.
