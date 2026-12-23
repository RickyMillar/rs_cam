# Brief: repair 6a, each warning reaches the program (K6, G-HEADERWARN)

Status: ready. It starts after the commit of repair 4. Findings: B-7 (`refute_B.md` 2), C-6 and the report part of C-9
(`refute_C.md` 5), D-4 and D-6 (`findings_D.md`), `fix_ringdrop_report.md` line 178.

## The fault

`Consequence::Warn` says: "every surface names the finding: the export result, the G-code header and the GUI pre-flight
chips". That is not so. `ProjectSession::export_warnings_walk` (`session/compute/export.rs`) names a finding only when its
id has an arm in `Gate`. About 85 ids warn, and 17 gates exist. So a program can leave wood, cut the board or lose an
offset loop, and its header is silent. The console and the GUI inspector have the same finding.

## The law

A finding of an emitted op that is active and whose id warns is in the export rows, one time. No finding refuses.

## The design

1. One new gate, the last one of `Gate::ALL`: `CurrentFindings`. Its arm walks the current findings of each op in `emitted`.
2. The findings come from the owner that the verdict reads, not from a second list. `verdict_findings`
   (`session/verdict.rs`) reads `diagnose_toolpath_with_held_trace` for each op, then `diagnostics_from_project`. The rule
   "this finding counts" is `class_of` there: use it, do not write it again.
3. `export_warnings_walk` gets the report as `&ToolLoadReport` and the trace as a plain reference. So the arm calls
   `diagnose_toolpath_at_depth` with that report. It builds no second report (one build is about 12 s on a large project).
4. No repeat: a row whose `(id, op)` a gate raised already is dropped. The text of the gate stands.
5. Two ids can name one fact, for example a load row and `export.stated_cut_over_limit`. Make a table of these pairs from
   the code. Report the table. Do not add a rule for a pair without the lead.
6. Project findings (scope `Project`, `Setup` or `Tool`), such as the pin findings: the arm includes those that concern an
   emitted op, its setup or its tool. It starts no new holder sweep. It reads the evidence that the session holds.
7. When the general gate makes a special gate unnecessary (same id, same text, same condition), delete the special gate.
   Keep a gate that has its own condition or text. State which you deleted.
8. B-7, second part: the depth of a Chamfer comes from `chamfer_depth_mm`, not from the width
   (`compute/operation_configs.rs`, `depth_semantics`). Then `geom.depth_beyond_stock` finds a 60 degree chamfer.
9. C-6 and C-9, the report only: one new id `geom.obstacle_removed_cut`, `warn(Danger::Part)`, for the fed length or the
   holes that a clamp removes. A hole over an opening uses `geom.selection_note`. The motion does not change.
   The parts 1 to 8 come first. If 9 needs more than the small change that `refute_C.md` 5 states, stop and report.

## What must not change

- No move. Remove the comment lines of each program: the rest is byte-equal for the 22 programs of the speed gate and the 91
  programs of `lead/cut/board/out_4b`.
- A clean job gets no new line. The header must stay useful: too many lines hide the one that matters.

## Measure first, then report to the lead before you change a class

Count the new header lines for each id over the speed gate programs, the 91 programs and `planning/fixtures/rivmap100`.
Give a table: id, number of ops, one example text. Some ids can be `warn` although they only inform (`feeds.*`, `config.*`,
`compat.*`). Do not change a `warn` to `INFO`. Name the candidates and the reason; the lead decides.

## Speed of the app

The GUI reads `export_warnings` on each repaint through its memo (`session/export_memo.rs`). The memo key must hold each
new input of the walk. Measure the walk time on rivmap100 before and after. The sentry
`frame_time_after_generate_g_frametime` (viz) stays green.

## Proof

- Sentry `each_warning_reaches_the_program_g_headerwarn`, red on the base:
  a. an op with a trace of depth 16 in 10 mm stock: the header and `export_warnings` hold `geom.depth_beyond_stock`;
  b. a 60 degree chamfer of width 7 in 10 mm stock: the same id;
  c. an op that leaves wood: `geom.standing_material`;
  d. a split profile loop: `geom.profile_loop_split`;
  e. each id of `CONSEQUENCES` that warns passes the gate from a made finding (walk the table, write no list);
  f. a finding that a gate raised already comes one time; an `INFO` finding and a superseded finding do not come;
  g. an op outside `emitted` gives no row;
  h. a clean job has the same header as before.
- Injections: drop the new gate; drop the rule for repeats; read `INFO` ids too; read ops that are not emitted; read the
  width of the chamfer as its depth. Each one turns a named part of the sentry red.
- Tests that can move: `a_job_with_each_finding_exports_and_names_it_k6`, `the_summary_names_each_finding_k6`,
  `a_collision_is_the_same_warning_on_every_surface_q6` (viz), the depth tests of `refute_B.md` 2, a count of `Gate::ALL`,
  goldens that hold a header. For each expected value that changes: name it, and show that the new line is a true finding.

## Rules

`.claude/agents/rs-cam-implementer.md` holds the machine rules. Do not commit. Write
`planning/cut_safety_review_2026-12-23/fix_6a_header_report.md`. Split long test runs into parts of less than 10 minutes.
Update `diagnostics/CLAUDE.md` (4,000 characters or fewer) and `FEATURE_CATALOG.md` if a claim changes.

## Stop and ask

- A move changes.
- A warning id has no true finding in a real job, but comes on most of them.
- The walk needs a new sweep or a second load report.
