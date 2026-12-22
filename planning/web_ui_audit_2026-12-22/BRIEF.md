# Web UI audit: the shared brief (2026-12-22)

## Goal

The operator considers a web front end: a browser client and a Rust server
that owns `ProjectSession`. It runs on one PC first and in a cloud later.
Before any build, we need the full picture of the present egui interface.
This audit records FACTS. The lead makes the architecture from all areas.
Do not design the architecture, and do not recommend for or against the move.

Base: HEAD `e3da54be0`. Paths below are under `crates/rs_cam_viz/src/`
unless they name another crate. Read root `CLAUDE.md`, the crate file and the
`CLAUDE.md` of each folder in your area first.

## The questions for each area

1. Which surfaces exist (panel, row, modal, wizard, menu, chart, viewport
   layer, notice), and how does the operator reach each one?
2. What can the operator DO there, and what does each act write?
3. What does the surface READ, from where, how large, and how often?
4. Which RULES does the GUI crate own (validation, derivation, defaults,
   order, refusal text, freshness, undo)? A browser client must not
   re-implement these, so this is the most important question.
5. What is hard on the web: per-frame work, bulk data, native dialogs, local
   files, threads, shared memory (`Arc`), hover reads that call the core?

## The one output file

Write only `planning/web_ui_audit_2026-12-22/areas/<AREA>.md`:

1. `## Summary`: at most 25 lines. The shape of the area and its surprises.
2. `## Rows`: one fenced block that starts with ```jsonl. One JSON object on
   each line, no comments, no trailing commas. The lead parses it.
3. `## Notes`: what the rows cannot hold, at most 80 lines.
4. `## Not covered`: each file or part that you did not read, and why.

Row types (`t`). Every row has `src`: a list of `"path:line"` you opened.

- `surface`: `id` (dotted, for example `setup.stock`), `name`, `kind`,
  `opens_from`, `purpose`, `states` (list: empty, error, stale, busy, ...),
  `size` (`S` under 10 controls and reads, `M` to 30, `L` above).
- `act`: `surface`, `label`, `input` (button, number, text, choice, toggle,
  drag, key, click-3d, menu, file), `writes` (exact: `Command::X`,
  `AppEvent::X`, `UiCommand::X`, `Job::X`, or `local:<state field>`),
  `undo` (true, false or `unknown`), `continuous` (true for a drag or a live
  edit).
- `read`: `surface`, `data`, `source` (exact method, function or field),
  `type` (Rust type), `bulk` (`small`, `list`, `bulk`), `when` (`frame`,
  `change`, `demand`, `hover`), `query` (the `Query` or `UiQuery` row that
  already gives it, else null).
- `rule`: `surface`, `rule` (one sentence), `owner` (`core`, `viz_state`,
  `viz_controller`, `viz_ui`), `kind` (validation, derivation, default,
  order, refusal, freshness, undo, format, view), `sentry` (test name or
  null). Always record a rule with a `viz_*` owner. Record a `core` rule only
  when the UI calls it live.
- `hard`: `surface`, `what`, `why`.

Group acts and reads that are identical in form (for example 12 numeric
fields that all send the same event) in ONE row, with the count in `label` or
`data`. Do not group rows with different targets.

## Quality rules

- Follow each write to its real target. A button that pushes an `AppEvent`
  gives that event; name the `Command` in the handler too, as
  `AppEvent::X -> Command::Y`, when you can see it.
- Search for callers before you say that something is unused.
- Write `unknown` when you did not verify. Do not guess and do not fill a gap
  from a name. An honest `Not covered` line is better than a false row.
- A doc comment can be stale. The code is the fact.
- Before you finish, check your file: each JSONL line parses (a short
  `python3 -I -c` script is allowed), and each `.rs` file of your area is in a
  `src` or in `Not covered`.
- No cargo, no build, no test, no git write, no GUI start. Edit no code.
- Final message: at most 12 lines: counts for each row type, the three facts
  that matter most, and what you did not cover.
