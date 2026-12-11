# S1C steps S2 and S3: the report of the implementer (2026-12-12)

Design: `STAGE1C_DESIGN.md` sections 2 to 5. Step S1 (core door) is
commit 10bfd76bd. This stage writes the S2 sentry and moves every GUI
reader onto the one report. Nothing is committed.

## 1. What the stage built

- The S2 sentry `crates/rs_cam_viz/tests/one_verdict_on_every_surface_s1c.rs`
  (pass A: the simulated dome job; pass B: a feed edit on op 0 through
  `AppState::apply`). The `// S4:` list is at the end of the file.
- One GUI door to the report: `state::freshness::verdict_report(session,
  gui, sim)`. It reads the cached findings (`cached_verdict_findings`), the
  export rows (`io::export::preflight_warnings`) and the in-flight set
  (`ToolpathRun::Computing`).
- The cache of design 2.5: `SimulationTriageCache` holds one entry with the
  triage AND the `VerdictFindings`, built together on a key miss
  (`state/simulation.rs`, `state/simulation/issue_triage.rs`).
- The one tone map `ui/verdict.rs` (`tone_role`, `tone_color`) and
  `banner_line` (the inspector banner word and line).
- Core text only (`session/verdict.rs`): the singular "1 note"
  (`notes_text`), the private count rule `is_counted`, and
  `VerdictReport::counted_to_act_on` / `counted_notes`. No new computation.

## 2. Each surface: the old text and the new text

| Surface | Old | New | File |
|---|---|---|---|
| Run order row (Simulation) | flag chips per limit/issue kind, or "✓ all clear" | `OpReport::word()` in the tone colour, `line()` on hover; an op with no simulated boundary gets a row with its word (F13) | `ui/sim_op_list.rs` (`draw_toolpath_rows`, `draw_verdict_chip`, `draw_unsimulated_rows`, `op_row_word`) |
| Simulation inspector header | counts of safety / actions / advisories, plus a high-air caption | `headline()` in the project tone; the not-measured abstention stays | `ui/sim_diagnostics.rs` (`header_line`, `verdict_line`, `draw_status_header`) |
| Warnings tab badge | safety + action count of the triage | `counts.to_act_on` (`warnings_badge`, `badge_of`) | `ui/sim_diagnostics.rs` |
| Warnings tab body | triage rows | first the findings to act on ("{op}: {face}", detail on hover), then the triage rows | `ui/sim_diagnostics.rs` (`draw_warnings_tab`) |
| Cut metrics header | "n outside limit" / "n not measured" / "within limits" | no trailing word | `ui/sim_diagnostics.rs` |
| Readiness banner | READY / REVIEW fold of `CheckStatus` | `headline()` in the tone tint | `ui/readiness_panel.rs` (`draw_verdict_banner`) |
| Readiness rows | Operations, Rapid collisions, Holder clearance check rows | "Ops c/e current" (+ " · n out of date"), one row per counted finding to act on (R-A order), a closed "Notes (n)" drawer, then Simulation | `ui/readiness.rs` (`rows`, `ReadinessPage`, `ReadinessRow`), `ui/readiness_panel.rs` |
| Status bar | "Toolpaths n/m" and "Collisions N" | "Ops c/e current · n to act on · m notes", hover `headline()`, DANGER when n > 0 | `ui/status_bar.rs` (`toolpath_label`, `StatusVerdict`) |
| Workspace bar dots | four badge functions (toolpath, collision, simulation, readiness) | Toolpaths and Readiness: `(headline(), tone_role(project.tone()))`; Simulation: "Simulation out of date" (Caution) or "Simulation current" (Ok) | `ui/workspace_bar.rs` (`tab_dot`, `simulation_dot`) |
| Freshness stale reason | "regenerate {} first" | "{op}: {OpReport::line()}" (for example "Rough: Out of date: regenerate") | `state/freshness.rs` (`stale_reason`) |

## 3. Deleted (GUI side, design 2.4)

- `sim_op_list.rs`: `ToolpathStatusFlag`, `toolpath_status_flags`,
  `draw_toolpath_status_flags`, "✓ all clear", `issue_kind_short_label`,
  `issue_kind_color`, `issue_kind_detail`, and their 2 unit tests.
- `sim_diagnostics.rs`: `warnings_badge_for`, the old
  `warnings_badge(safety, actions)`, the count arms of `verdict_line`,
  `draw_project_verdict_caption`, `CutMetricsSummary`.
- `readiness_panel.rs`: the `worst` `CheckStatus` fold, the Operations,
  Rapid collisions and Holder clearance rows.
- `status_bar.rs`: the toolpath count and the "Collisions N" label.
- `workspace_bar.rs`: `toolpath_badge`, `collision_badge`,
  `simulation_badge`, `readiness_badge`.
- `freshness.rs`: the text "regenerate {} first".
- `issue_triage.rs`: `cached_project_verdict` (now `cached_verdict_findings`).
- Core items kept as the brief says: `ProjectVerdict`,
  `ProjectDiagnostics::verdict`, `Severity::is_actionable`.

## 4. Where the code differs from the design

1. `ui/verdict.rs`, not `ui/components/verdict.rs`: `components/mod.rs`
   belongs to the kit agent.
2. `banner_line` is in `ui/verdict.rs`, not in
   `properties/operations/validate.rs` (a private module; its re-exports
   are in dirty files of another session). It is NOT wired into the
   inspector header: `properties/toolpath_panel/header.rs` and
   `toolpath_panel.rs` are not my files. The header keeps its own
   `RunState` words. The sentry holds `banner_line` against the row word.
3. `collect_diagnostics` is KEPT (design section 5 stop rule): the issue
   stack needs its `fix()` and `notice()`. F11 stays open: the banner and
   the issue stack can disagree.
4. `readiness.rs` keeps `CheckStatus`, `freshness_counts`,
   `operations_check`, `simulation_check`, `rapid_collision_*`,
   `holder_clearance_*`, `tool_load_check` and `feeds_above_stated_*`:
   `preflight.rs`, the holder tests, the q6 test, the loadregen test and
   the freshness controller tests read them. The feeds-above-stated block
   of Readiness stays (`readiness_shows_the_limits_g_readylimits`).
5. Product change: Readiness drops the Holder clearance "Not checked" row
   and the Rapid collisions row. A check that did not run is no finding.
6. The Readiness ops row adds " · n out of date" (core `ops_stale`) after
   the core `ops_line`. The old row named "edited since generation"; the
   one word for an edit is "out of date" (`ui/CLAUDE.md` Words).
7. R-A in this job: `Danger::ALL` is Machine, Tool, Part, so Tool findings
   sort above the cut into the model. Pass A order:
   `export.feed_above_stated` (Tool) x2, `load.chipload.unmodeled`,
   `load.power.unmodeled`, `load.deflection.unmodeled` (Tool),
   `safety.cuts_into_model` (Part), `project.air_cut_high` (Part).
   The sentry asserts R-A where it holds: the rows follow `Danger::ALL`,
   the cut into the model is the first Part row, and only Machine or Tool
   rows go above it. The lead must rule whether the cut into the model
   must be the top row in spite of Tool rows. Also note: three
   `load.*.unmodeled` findings are to act on (Tool danger).
8. `ui/CLAUDE.md`: the line is NOT added. The file holds 3,998 characters
   (the rewrite of another agent); one more line breaks the 4,000 limit.
   Proposed line for the lead, under Invariants:
   "- Every verdict word, count and headline comes from
   `state::freshness::verdict_report` (`one_verdict_on_every_surface_s1c`)."

## 5. Test migrations (files outside the brief list, changed because a
deleted item or a moved text broke them)

| File | Old | New | Why |
|---|---|---|---|
| `state/simulation/tests.rs` | `poison()` on the old cache fields | the lock and the entry; `builds()`, `evidence_fp()` methods | cache shape of 2.5 |
| `controller/tests/freshness.rs` | readiness / toolpath badge asserts | `workspace_bar::tab_dot` asserts: "Out of date" + Caution after an edit, "To act on" + Danger for a collision; Readiness dot equals Toolpaths dot | badge functions deleted |
| `controller/tests/rapid_collision_verdict_g_rapidframe.rs` | GUI arm `cached_project_verdict` | `cached_verdict_findings(..).to_act_on` holds `PROJECT_HOLDER_COLLISION` | renamed cache door; the core and MCP `ProjectVerdict` arms stay |
| `tests/the_workspace_bar_is_a_strip_dc3.rs` | arm 4 on the badge functions | `the_tab_dots_read_the_one_verdict_s1c` | badge functions deleted |
| `tests/the_warnings_tab_reads_every_triage_class_f189.rs` | `warnings_badge_for` pins | `the_badge_counts_the_findings_to_act_on_f189` (`badge_of`) | badge source moved |
| `tests/the_sim_inspector_is_tabbed_ic3.rs` | arm (b) on the triage badge | `the_warnings_badge_counts_the_findings_to_act_on_ic3`; real inspector reads `warnings_badge(session, gui, sim)` | badge source moved |
| `tests/the_simulation_page_is_summary_first_dc6.rs` | arm 2: `verdict_line` reads `triage.safety` < `actions` < `advisories` | `the_verdict_line_reads_the_one_headline_dc6`: header reads `verdict_report(` + `headline()`; `verdict_line` prints the headline, counts no triage class, keeps `not_measured` | count arms deleted |
| `tests/air_cut_labels_name_their_denominator_lh1.rs` | needle "% of total runtime)" (in the deleted caption) | "{air_pct:.0}% of total runtime" (`air_cut_value`) | caption deleted |
| `tests/freshness_surfaces_g_freshrender.rs` | readiness_panel holds "{computed}/{enabled} current" and "edited since generation" | core `"Ops {}/{} current"`; panel prints `page.ops_line` and `page.ops_stale` with "out of date" | ops row is core text |
| `tests/no_surface_matches_a_limit_p29_10.rs` | `ui/sim_op_list.rs` reads `CheckRow` and `tone_color` on `ToneSurface::Row` | entry removed from both lists, with a comment | the row shows the op verdict, not a limit row |

No assertion on a finding id is weaker. The doc comment at
`tests/limits_fixture/mod.rs:370` (not my file) still names
`toolpath_status_flags`.

## 6. Injections (each restored with `command cp -f` from
`/tmp/s1c_s3/inj/`, then `cmp` clean)

| Injection | Red line |
|---|---|
| I1 `op_row_word` gives Clear for Done | `one_verdict_on_every_surface_s1c.rs:220`: "pass A: the Run order word of Face 5 is not the report word" left `Some(Clear)` right `Some(ActOn)` (Face 5 is the first Done op; Bottom face follows) |
| I3 `toolpath_label` counts GUI `Done` runs | `:275`: "pass B: the status bar says \"Ops 2/4 current · 2 to act on · 5 notes\", the run states give \"Ops 1/4 current\"" |
| I4 core `op_verdict` maps NotReady to NotGenerated | `:347`: left `Some(NotGenerated)` right `Some(Blocked)` (the scallop anchor) |
| I7 core `is_counted` returns true | `:255`: "pass A: the report count breaks the count rule" left 10 right 7 (red in pass A already: the rest rough has findings and no Done run) |

Green after restore: `test result: ok. 1 passed; 0 failed`.

## 7. Proof commands

All runs through `CARGO_LANE_SLOTS=1 timeout .. scripts/cargo_lane.sh`.

- `test -p rs_cam_core -q --lib session::verdict`: `test result: ok. 10 passed; 0 failed`.
- `check -p rs_cam_viz --all-targets -j 4`: rc 0.
- Gate set 1 (`--test` x14: the S2 sentry, `a_bottom_face_into_the_dome_is_to_act_on_s1c`,
  dc6, ic3, p29_10, g_cutcards, p22_0c, n4, g_depthstock, g_depthstockgui, f189,
  g_freshrender, dc3, lh1): 14 binaries, every line `test result: ok.` (rc 0).
- Gate set 2 (31 related viz `--test` binaries, `--no-fail-fast`): 30 ok, 1 red
  NOT mine: `workspace_menu_complete_g_wsmenu`
  ("no Workspace menu in menu_bar.rs"; `menu_bar.rs` is dirty work of another
  session).
- Whole viz lib (`--lib -j 4 -- --test-threads 2`, 36 GiB free): the run hit the
  900 s timeout (rc 124) at 741 of 741 started; the long test was
  `compute::worker::tests::with_no_settings_the_budget_is_half_of_the_system_memory`
  (over 60 s; not in a file of mine). One red in my file:
  `controller::tests::freshness::freshness_does_not_outrank_a_collision`
  ("Out of date · Scallop: Out of date: regenerate"). Cause: the S1C count rule.
  The fixture has one op; the test edited it, so the collision finding of that
  op is void with its result. Fix: the test no longer edits the op (comment in
  the test). Rerun `--lib controller::tests::freshness`:
  `test result: ok. 19 passed; 0 failed`. The lib tests
  `rapid_collision_verdict_g_rapidframe` and
  `a_result_adoption_rebuilds_the_triage_once_g_cachekeys` passed inside the
  lib run (no FAILED line for them); they have no separate result line.
- `clippy -p rs_cam_viz --all-targets -j 4 -- -D warnings`: rc 0 (after two
  lint fixes in my test files).
- Rerun after the lint fixes: S2 sentry `test result: ok. 1 passed`; p29_10
  `test result: ok. 5 passed`.
- `rustfmt --edition 2024 --check` on each of my files: clean.
  `git status --short` before and after the format pass: no change.
- NOT run: the core clippy line (turn limit).

## 8. What S4 must know

- The GUI door is `rs_cam_viz::state::freshness::verdict_report`; MCP must
  call the same core pair (`verdict_findings` + `verdict_report`) with the
  same export rows (`io::export::preflight_warnings`) and in-flight set.
- `cached_verdict_findings` is the cached GUI read; never call
  `verdict_findings` in a draw path.
- The `// S4:` list at the end of the sentry names the three asserts.
- Core `ProjectVerdict`, `ProjectDiagnostics::verdict`,
  `Severity::is_actionable` stay; the GUI reads none of them now except the
  rapidframe test arms (core and MCP).
- No deletion broke the MCP or CLI compile.

## 9. Not done

- `banner_line` is not wired into the toolpath inspector header (files of
  another session).
- The Toolpaths rail row chip (`toolpath_panel.rs`, not my file).
- `preflight.rs:325` still says "Stale — regenerate {} first" (not my file).
- `collect_diagnostics` stays (F11 open).
- The core clippy line was not run. The whole viz lib did not finish in
  900 s (see section 7); a clean full lib result line is still open.
- The lead must rule on R-A with Tool rows (4.7), and on the count rule in
  `freshness_does_not_outrank_a_collision`: a collision of an op that is out
  of date does not count now.
- The `ui/CLAUDE.md` line (size limit; see 4.8).
- Cost: `preflight_warnings` and `verdict_report` run several times per
  frame (status bar, workspace bar x2, Readiness, the Simulation page).
  The findings are cached; the export rows are not. Measure before S4.
